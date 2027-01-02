//! Android container image validation (`system.img` / `vendor.img`), staging, and
//! Waydroid-compatible `baize.prop` + headless M1 `init.rc` overlay generation.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

/// Ext4 superblock lives at byte offset 1024 (`0x400`); `s_magic` (`0xEF53` LE) is at `+0x38`.
const EXT4_MAGIC_OFFSET: u64 = 0x438;
const EXT4_SUPER_MAGIC: [u8; 2] = [0x53, 0xEF];

/// Metadata baked at `/vendor/etc/baize-runtime.json` inside source-built Baize Minimal
/// Android Runtime images. Lets `aginx-android` skip legacy third-party Waydroid binary
/// patches and `LD_PRELOAD` shims when running our native pure-64-bit runtime.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BaizeRuntimeMeta {
    pub runtime: String,
    pub version: String,
    #[serde(default)]
    pub android_api: u32,
    #[serde(default)]
    pub abi: String,
    #[serde(default)]
    pub pure_64bit: bool,
    #[serde(default)]
    pub native_gralloc_align64: bool,
    #[serde(default)]
    pub native_gralloc_ion: bool,
    #[serde(default)]
    pub native_audio_fifo: bool,
    #[serde(default)]
    pub native_baize_clip: bool,
    #[serde(default)]
    pub built_at: String,
}

/// Strip the 32-bit-only `android.hardware.media.omx` HIDL HAL declaration from a VINTF
/// `manifest.xml` when running on a pure-64-bit runtime without `mediacodec`/`IOmxStore`.
/// Otherwise `mediaserver` deadlocks forever polling `IOmxStore/default`, which blocks
/// `MediaCodec.createDecoderByType()` -> `MediaProvider` FUSE (`/storage/emulated/0`) -> apps!
pub fn strip_missing_omx_from_vintf_manifest(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find("<hal") {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let Some(end_rel) = tail.find("</hal>") else {
            out.push_str(tail);
            return out;
        };
        let end = end_rel + "</hal>".len();
        let block = &tail[..end];
        if block.contains("<name>android.hardware.media.omx</name>") {
            // Drop trailing newline after the removed block to keep XML tidy
            rest = tail[end..].strip_prefix('\n').unwrap_or(&tail[end..]);
        } else {
            out.push_str(block);
            rest = &tail[end..];
        }
    }
    out.push_str(rest);
    out
}

/// Clamp Android `ro.*build.fingerprint`, `ro.build.display.id`, `ro.build.description`, and
/// `ro.*build.version.incremental` lines so `ro.build.fingerprint` (including Android 13 `init`'s
/// synthesized fallback) and `ro.build.display.id` stay strictly <= Bionic's legacy 91-byte
/// `PROP_VALUE_MAX` (`__system_property_get()` limit). Native app SDKs (e.g. WeChat loginprecheck)
/// calling `__system_property_get()` fail with empty strings if these exceed 91 bytes.
/// Returns `(updated_text, did_change)`.
pub fn clamp_long_build_props(prop_text: &str) -> (String, bool) {
    const PROP_VALUE_MAX_LEGACY: usize = 91;
    const SHORT_FP: &str = "Baize/baize_arm64/baize:13/TQ3A.230901.001/1.0.0:userdebug/test-keys";
    let mut out = String::with_capacity(prop_text.len() + 96);
    let mut changed = false;
    let mut has_root_fp = false;
    let mut has_sys_fp = false;
    for line in prop_text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if key == "ro.build.fingerprint" {
                has_root_fp = true;
            }
            if key == "ro.system.build.fingerprint" {
                has_sys_fp = true;
            }
            if val.len() > PROP_VALUE_MAX_LEGACY {
                if key == "ro.build.fingerprint" || key.ends_with(".build.fingerprint") {
                    out.push_str(key);
                    out.push('=');
                    out.push_str(SHORT_FP);
                    out.push('\n');
                    changed = true;
                    continue;
                }
                if key == "ro.build.display.id" {
                    out.push_str("ro.build.display.id=TQ3A.230901.001\n");
                    changed = true;
                    continue;
                }
                if key == "ro.build.description" {
                    out.push_str("ro.build.description=baize_arm64-userdebug 13 TQ3A.230901.001 1.0.0 test-keys\n");
                    changed = true;
                    continue;
                }
            }
            if (key == "ro.build.version.incremental" || key.ends_with(".build.version.incremental"))
                && val.len() > 16
            {
                out.push_str(key);
                out.push_str("=1.0.0\n");
                changed = true;
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    // Android 13 `init` synthesizes `ro.build.fingerprint` (>115B on `waydroid_arm64_only`)
    // if `/system/build.prop` only defines `ro.system.build.fingerprint` without an explicit
    // `ro.build.fingerprint`. Pin it explicitly whenever clamping system props.
    if has_sys_fp && !has_root_fp {
        out.push_str("ro.build.fingerprint=");
        out.push_str(SHORT_FP);
        out.push('\n');
        changed = true;
    }
    (out, changed)
}

/// Detect whether `vendor_root` belongs to a source-built Baize Minimal Android Runtime.
pub fn read_baize_runtime_meta(vendor_root: &Path) -> Option<BaizeRuntimeMeta> {
    let raw = fs::read_to_string(vendor_root.join("etc/baize-runtime.json")).ok()?;
    let meta: BaizeRuntimeMeta = serde_json::from_str(&raw).ok()?;
    if meta.runtime != "baize-android-runtime" {
        return None;
    }
    Some(meta)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerConfig {
    pub state_dir: PathBuf,
    pub data_dir: PathBuf,
    pub run_dir: PathBuf,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub headless: bool,
    pub hw_gpu: bool,
    pub enable_network: bool,
    pub adb_port: u16,
}

/// Read `[panel] width` / `height` from `/etc/aginx/device.toml` (D14: never hardcode panel dims).
pub fn parse_panel_dims_from_toml(toml_text: &str) -> (u32, u32) {
    let mut in_panel = false;
    let mut w: Option<u32> = None;
    let mut h: Option<u32> = None;
    for raw in toml_text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_panel = line == "[panel]";
            continue;
        }
        if in_panel {
            if let Some((k, v)) = line.split_once('=') {
                let val = v.trim().parse::<u32>().ok().filter(|&n| n >= 240);
                match k.trim() {
                    "width" => w = val,
                    "height" => h = val,
                    _ => {}
                }
            }
        }
    }
    (w.unwrap_or(720), h.unwrap_or(1280))
}

impl Default for ContainerConfig {
    fn default() -> Self {
        let state_dir = std::env::var("BAIZE_ANDROID_STATE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/var/lib/baize-android"));
        let home = std::env::var("BAIZE_HOME")
            .or_else(|_| std::env::var("AGINX_HOME"))
            .unwrap_or_else(|_| "/home".to_string());
        let data_dir = PathBuf::from(home).join("android/data");
        let run_dir = PathBuf::from("/run/baize-android");
        let dev_toml = fs::read_to_string("/etc/aginx/device.toml").unwrap_or_default();
        let (width, height) = parse_panel_dims_from_toml(&dev_toml);
        // Disable unauthenticated TCP adbd by default (opt-in via BAIZE_ANDROID_ADB=1).
        let adb_port = if std::env::var("BAIZE_ANDROID_ADB").ok().as_deref() == Some("1") {
            5555
        } else {
            0
        };
        Self {
            state_dir,
            data_dir,
            run_dir,
            width,
            height,
            dpi: 420,
            headless: true,
            hw_gpu: true,
            enable_network: true,
            adb_port,
        }
    }
}

/// Verify that `path` is a real raw ext4 filesystem image (not a zip, sparse Android image,
/// truncated download, or HTML error page). Returns its byte size on success.
pub fn validate_ext4_image(path: &Path) -> Result<u64> {
    let meta = fs::metadata(path)
        .with_context(|| format!("cannot stat image {}", path.display()))?;
    if !meta.is_file() {
        bail!("{} is not a regular file", path.display());
    }
    let len = meta.len();
    if len < 4096 {
        bail!(
            "{} is too small ({len} bytes) to be an ext4 filesystem image",
            path.display()
        );
    }
    let mut f = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut head = [0u8; 4];
    f.read_exact(&mut head)?;
    if head == [0x3A, 0xFF, 0x26, 0xED] {
        bail!(
            "{} is an Android sparse image (magic 0xed26ff3a); convert with simg2img first",
            path.display()
        );
    }
    if &head[..2] == b"PK" {
        bail!(
            "{} is a ZIP archive, not an unpacked raw ext4 .img",
            path.display()
        );
    }
    f.seek(SeekFrom::Start(EXT4_MAGIC_OFFSET))?;
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic)?;
    if magic != EXT4_SUPER_MAGIC {
        bail!(
            "{} is not a valid ext4 image (offset 0x438 magic={:02x}{:02x}, expected 53ef)",
            path.display(),
            magic[0],
            magic[1]
        );
    }
    Ok(len)
}

/// Stage validated `system.img` and `vendor.img` into `<state_dir>/images/` and create `<data_dir>`.
pub fn init_images(
    cfg: &ContainerConfig,
    system_src: &Path,
    vendor_src: &Path,
    symlink_only: bool,
) -> Result<(u64, u64)> {
    let sys_len = validate_ext4_image(system_src)?;
    let ven_len = validate_ext4_image(vendor_src)?;

    let img_dir = cfg.state_dir.join("images");
    fs::create_dir_all(&img_dir)?;
    fs::create_dir_all(&cfg.data_dir)?;

    for (src, name) in [(system_src, "system.img"), (vendor_src, "vendor.img")] {
        let dst = img_dir.join(name);
        let src_canon = fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
        if dst.exists() || dst.symlink_metadata().is_ok() {
            if fs::canonicalize(&dst).ok().as_ref() == Some(&src_canon) {
                continue;
            }
            let _ = fs::remove_file(&dst);
        }
        if symlink_only {
            #[cfg(unix)]
            std::os::unix::fs::symlink(&src_canon, &dst)
                .map_err(|e| anyhow!("symlink {} -> {}: {e}", dst.display(), src_canon.display()))?;
        } else {
            let tmp = img_dir.join(format!(".{name}.tmp"));
            fs::copy(&src_canon, &tmp)?;
            fs::rename(&tmp, &dst)?;
        }
    }
    Ok((sys_len, ven_len))
}

/// Detect host Qualcomm Adreno KGSL Mesa Turnip Vulkan HAL driver (`vulkan.turnip.so`)
/// when `/dev/kgsl-3d0` and `/dev/ion` are present.
/// Auto-enabled by default (M3); pass `--sw-gpu` or set `BAIZE_ANDROID_SW_GPU=1` to force SwiftShader (`pastel`).
#[allow(dead_code)]
pub fn detect_host_turnip_kgsl(want_hw_gpu: bool) -> Option<PathBuf> {
    if !want_hw_gpu || std::env::var("BAIZE_ANDROID_SW_GPU").ok().as_deref() == Some("1") {
        return None;
    }
    if !Path::new("/dev/kgsl-3d0").exists() || !Path::new("/dev/ion").exists() {
        return None;
    }
    for cand in [
        "/var/lib/diting-gpu/vulkan.turnip.so",
        "/vendor_a/lib64/hw/vulkan.adreno.so",
    ] {
        let p = Path::new(cand);
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    None
}

/// Patch Waydroid `gralloc.default.so` alignment from 2×2 pixels to 64×64 pixels so
/// Adreno 620 `fdl6_layout` 64-byte pitch & macrotile height requirements are always satisfied.
/// Returns `true` if patched (or already patched), `false` if the binary pattern is unrecognized.
pub fn patch_gralloc_default_align64(bytes: &mut [u8]) -> bool {
    let orig: [u8; 16] = [
        0x29, 0x05, 0x00, 0x91, // add x9, x9, #1
        0x4a, 0x05, 0x00, 0x91, // add x10, x10, #1
        0x39, 0xf9, 0x7f, 0x92, // and x25, x9, #~1
        0x49, 0xf9, 0x7f, 0x92, // and x9, x10, #~1
    ];
    let patched: [u8; 16] = [
        0x29, 0xfd, 0x00, 0x91, // add x9, x9, #63
        0x4a, 0xfd, 0x00, 0x91, // add x10, x10, #63
        0x39, 0xe5, 0x7a, 0x92, // and x25, x9, #~63
        0x49, 0xe5, 0x7a, 0x92, // and x9, x10, #~63
    ];
    if bytes.windows(patched.len()).any(|w| w == patched) {
        return true;
    }
    if let Some(pos) = bytes.windows(orig.len()).position(|w| w == orig) {
        bytes[pos..pos + patched.len()].copy_from_slice(&patched);
        return true;
    }
    false
}

/// Patch Mesa Turnip `fallback_gralloc_get_buffer_info` to return `DRM_FORMAT_MOD_LINEAR` (0)
/// instead of `DRM_FORMAT_MOD_INVALID` (`0x00ffffffffffffff`), so `gralloc.default` AHardwareBuffers
/// use Adreno `TILE6_LINEAR` (compatible with CPU `GraphicBufferMapper::lock` & zero GPU page faults)
/// while all internal GPU render targets & textures retain full `TILE6_3` + UBWC speed.
pub fn patch_turnip_fallback_gralloc_linear(bytes: &mut [u8]) -> bool {
    let orig: [u8; 20] = [
        0x69, 0x36, 0x00, 0xb9, // str w9, [x19, #0x34]
        0x6b, 0x16, 0x00, 0xb9, // str w11, [x19, #0x14]
        0x0b, 0xe0, 0xff, 0x92, // mov x11, #0xffffffffffffff (DRM_FORMAT_MOD_INVALID)
        0x49, 0x09, 0x40, 0xb9, // ldr w9, [x10, #0x8]
        0x6b, 0x06, 0x00, 0xf9, // str x11, [x19, #0x8]
    ];
    let patched: [u8; 20] = [
        0x69, 0x36, 0x00, 0xb9,
        0x6b, 0x16, 0x00, 0xb9,
        0xeb, 0x03, 0x1f, 0xaa, // mov x11, xzr (DRM_FORMAT_MOD_LINEAR = 0)
        0x49, 0x09, 0x40, 0xb9,
        0x6b, 0x06, 0x00, 0xf9,
    ];
    if bytes.windows(patched.len()).any(|w| w == patched) {
        return true;
    }
    if let Some(pos) = bytes.windows(orig.len()).position(|w| w == orig) {
        bytes[pos..pos + patched.len()].copy_from_slice(&patched);
        return true;
    }
    false
}

/// Inject `setenv LD_PRELOAD /vendor/lib64/libbaize_ion_ashmem.so` into Android's
/// `vendor.gralloc-2-0` service `.rc` definition so `ashmem_create_region` allocates ION DMA-BUFs.
pub fn inject_allocator_ion_preload_rc(orig_rc: &str) -> String {
    if orig_rc.contains("libbaize_ion_ashmem.so") {
        return orig_rc.to_string();
    }
    let mut out = String::with_capacity(orig_rc.len() + 64);
    let mut inserted = false;
    for line in orig_rc.lines() {
        out.push_str(line);
        out.push('\n');
        if !inserted && line.trim_start().starts_with("service vendor.gralloc-2-0") {
            out.push_str("    setenv LD_PRELOAD /vendor/lib64/libbaize_ion_ashmem.so\n");
            inserted = true;
        }
    }
    out
}

pub const CAPSULE_PKG: &str = "com.baize.capsule";
pub const CAPSULE_HOME_ACTIVITY: &str = "com.baize.capsule/.BaizeHomeActivity";
pub const CAPSULE_NOTIF_LISTENER: &str = "com.baize.capsule/.BaizeNotifListener";
pub const CAPSULE_IME_ID: &str = "com.baize.capsule/.BaizeImeService";
pub const VENDOR_CAPSULE_APK: &str = "/vendor/app/BaizeCapsule/BaizeCapsule.apk";

/// LineageOS / Waydroid system packages that duplicate native Baize OS apps or spin
/// idle background daemons inside the container. Disabled once per `userdata.img` via
/// `pm disable-user --user 0` (non-destructive, reversible; preserves SystemUI, Settings,
/// WebView, PackageInstaller, PermissionController, MediaProvider, DocumentsUI, NetworkStack).
pub const BLOAT_SYSTEM_PACKAGES: &[&str] = &[
    "org.lineageos.jelly",
    "org.lineageos.aperture",
    "org.lineageos.eleven",
    "org.lineageos.etar",
    "org.lineageos.recorder",
    "org.lineageos.updater",
    "org.lineageos.waydroidupdater",
    "org.lineageos.setupwizard",
    "com.stevesoltys.seedvault",
    "org.calyxos.backup.contacts",
    "com.android.calculator2",
    "com.android.deskclock",
    "com.android.contacts",
    "com.android.dialer",
    "com.android.messaging",
    "com.android.gallery3d",
    "com.android.email",
    "com.android.camera2",
    "com.android.nfc",
    "com.android.bluetooth",
    "com.android.printspooler",
    "com.android.bips",
    "com.android.wallpaper.livepicker",
    "com.android.wallpapercropper",
    "com.android.wallpaperbackup",
    "com.android.cellbroadcastreceiver",
    "com.android.cellbroadcastservice",
    "com.android.stk",
    "com.android.emergency",
    "com.android.localtransport",
    "com.android.dynsystem",
    "com.android.managedprovisioning",
    "com.android.onetimeinitializer",
    "com.android.providers.calendar",
    "com.android.statementservice",
];

/// Heavy built-in Android shell packages replaced ONLY after `com.baize.capsule` is verified
/// installed (saves ~327 MB combined RSS: 172 MB Launcher3 + 155 MB LatinIME).
pub const CAPSULE_REPLACED_PACKAGES: &[&str] = &[
    "com.android.launcher3",
    "com.android.inputmethod.latin",
];

/// Generate Android vendor overlay properties (`/vendor/waydroid.prop`) tuned for
/// ANGLE over Adreno KGSL Turnip (M3 hardware GPU) with automatic SwiftShader (`pastel`) fallback,
/// Simplified Chinese (`zh-CN`) locale, and hidden redundant Android 3-button navbar (`qemu.hw.mainkeys=1`).
pub fn generate_baize_props_with_hw_gpu(cfg: &ContainerConfig, use_turnip_kgsl: bool) -> String {
    let (gralloc, egl, vulkan) = if !cfg.headless {
        ("gbm", "mesa", "freedreno")
    } else if use_turnip_kgsl {
        ("default", "angle", "turnip")
    } else {
        ("default", "angle", "pastel")
    };
    let adb_props = if cfg.adb_port > 0 {
        format!(
            "ro.adb.secure=0\n\
             persist.sys.usb.config=adb\n\
             service.adb.tcp.port={}\n",
            cfg.adb_port
        )
    } else {
        "ro.adb.secure=1\n\
         persist.sys.usb.config=none\n\
         service.adb.tcp.port=-1\n"
            .to_string()
    };
    format!(
        "# Generated by aginx-android (Baize Android Container Runtime)\n\
         ro.product.baize.sandbox=1\n\
         ro.hardware.gralloc={gralloc}\n\
         ro.hardware.egl={egl}\n\
         ro.hardware.vulkan={vulkan}\n\
         ro.hardware.hwcomposer=waydroid\n\
         ro.hardware.camera=default\n\
         ro.hardware.lights=default\n\
         ro.opengles.version=196608\n\
         ro.sf.lcd_density={dpi}\n\
         qemu.hw.mainkeys=1\n\
         ro.radio.noril=yes\n\
         persist.sys.disable_rescue=true\n\
         ro.product.locale=zh-CN\n\
         persist.sys.locale=zh-CN\n\
         persist.sys.language=zh\n\
         persist.sys.country=CN\n\
         persist.sys.timezone=Asia/Shanghai\n\
         waydroid.xdg_runtime_dir=/run/xdg\n\
         waydroid.wayland_display=wayland-0\n\
         waydroid.display_width={w}\n\
         waydroid.display_height={h}\n\
         persist.waydroid.width={w}\n\
         persist.waydroid.height={h}\n\
         waydroid.host.uid=0\n\
         waydroid.host.gid=0\n\
         waydroid.active_apps=Waydroid\n\
         waydroid.stub_sensors_hal=1\n\
         persist.waydroid.use_subsurface=false\n\
         persist.waydroid.no_presentation=true\n\
         persist.waydroid.uevent=false\n\
         sys.use_memfd=true\n\
         debug.sf.nobootanimation=1\n\
         {adb_props}",
        dpi = cfg.dpi,
        w = cfg.width,
        h = cfg.height,
        adb_props = adb_props,
    )
}

/// Generate shell-UID (`uid=2000`, `com.android.shell`) settings script injected at
/// `/vendor/bin/baize-android-settings.sh`. Android 13 `AppOpsService.checkPackage` requires
/// a real Android UID (`2000` = `shell`) for `settings put`; running as `uid=0` throws NPE.
pub fn generate_baize_settings_script() -> &'static str {
    "#!/system/bin/sh\n\
     # Generated by aginx-android — runs as uid=2000 (shell) for SettingsProvider/AppOps\n\
     settings put global captive_portal_mode 0 2>/dev/null || true\n\
     settings put global captive_portal_detection_enabled 0 2>/dev/null || true\n\
     settings put global captive_portal_use_https 1 2>/dev/null || true\n\
     settings put global captive_portal_http_url http://connect.rom.miui.com/generate_204 2>/dev/null || true\n\
     settings put global captive_portal_https_url https://connect.rom.miui.com/generate_204 2>/dev/null || true\n\
     settings put global captive_portal_fallback_url http://connect.rom.miui.com/generate_204 2>/dev/null || true\n\
     settings put global captive_portal_other_fallback_urls http://connectivitycheck.platform.hicloud.com/generate_204 2>/dev/null || true\n\
     settings put global device_provisioned 1 2>/dev/null || true\n\
     settings put global window_animation_scale 0 2>/dev/null || true\n\
     settings put global transition_animation_scale 0 2>/dev/null || true\n\
     settings put global animator_duration_scale 0 2>/dev/null || true\n\
     settings put secure user_setup_complete 1 2>/dev/null || true\n\
     settings put secure lockscreen.disabled 1 2>/dev/null || true\n\
     settings put secure icon_blacklist rotate,headset,managed_profile,cast,hotspot,bluetooth,nfc,zen,alarm_clock,volume,mobile,airplane 2>/dev/null || true\n\
     settings put system screen_off_timeout 2147483647 2>/dev/null || true\n"
}

/// Generate shell-UID (`uid=2000`) install/upgrade & activation script for `com.baize.capsule`
/// (default HOME, allowed NotificationListener, and default IME). Running as `uid=2000` satisfies
/// Android 13 `AppOpsService.checkPackage` for `pm install/uninstall`, `cmd notification`, and `ime`.
pub fn generate_baize_capsule_activate_script() -> String {
    format!(
        "#!/system/bin/sh\n\
         # Generated by aginx-android — install/upgrade & activate BaizeCapsule (uid=2000)\n\
         if [ -f \"{apk}\" ]; then\n\
             CUR_SIG=\"$(sha256sum \"{apk}\" 2>/dev/null | cut -d' ' -f1)\"\n\
             OLD_SIG=\"$(cat /data/local/tmp/.baize_capsule_sha 2>/dev/null || true)\"\n\
             if [ \"$CUR_SIG\" != \"$OLD_SIG\" ] || ! pm path {pkg} >/dev/null 2>&1; then\n\
                 OUT=\"$(pm install -r -g \"{apk}\" 2>&1 || true)\"\n\
                 if ! echo \"$OUT\" | grep -q 'Success'; then\n\
                     if echo \"$OUT\" | grep -qE 'INCOMPATIBLE|SIGNATURES|DOWNGRADE'; then\n\
                         pm uninstall {pkg} >/dev/null 2>&1 || true\n\
                         OUT=\"$(pm install -r -g \"{apk}\" 2>&1 || true)\"\n\
                     fi\n\
                 fi\n\
                 if echo \"$OUT\" | grep -q 'Success'; then\n\
                     echo \"$CUR_SIG\" > /data/local/tmp/.baize_capsule_sha\n\
                 fi\n\
             fi\n\
         fi\n\
         if ! pm path {pkg} >/dev/null 2>&1; then\n\
             exit 0\n\
         fi\n\
         cmd package set-home-activity {home} >/dev/null 2>&1 || true\n\
         cmd notification allow_listener {notif} >/dev/null 2>&1 || true\n\
         ime enable {ime} >/dev/null 2>&1 || true\n\
         ime set {ime} >/dev/null 2>&1 || true\n",
        apk = VENDOR_CAPSULE_APK,
        pkg = CAPSULE_PKG,
        home = CAPSULE_HOME_ACTIVITY,
        notif = CAPSULE_NOTIF_LISTENER,
        ime = CAPSULE_IME_ID,
    )
}

/// Generate root-UID slimming & Ethernet re-validation script injected at
/// `/vendor/bin/baize-android-slim.sh` and triggered right after `baize-android-settings.sh`.
/// Note: `BaizeCapsule.apk` install/upgrade & activation run as `uid=2000` in
/// `baize-android-capsule-activate.sh`, and disabling `launcher3`/`latin` runs afterward
/// in `baize-android-post-capsule.sh`.
pub fn generate_baize_slim_script() -> String {
    let mut s = String::from(
        "#!/system/bin/sh\n\
         # Generated by aginx-android — Ethernet guard + one-time bloat trim (root)\n\
         if ip link show eth0 >/dev/null 2>&1; then\n\
             ip link set eth0 mtu 1400 2>/dev/null || true\n\
             # Wait briefly for initial DhcpClient lease; only bounce eth0 cleanly (2s gap) if\n\
             # no IPv4 lease or NetworkMonitor did not validate yet (avoids DhcpClient EBADF race).\n\
             NEED_BOUNCE=1\n\
             for _ in 1 2 3 4 5; do\n\
                 if ip -4 addr show dev eth0 2>/dev/null | grep -q 'inet '; then\n\
                     if dumpsys connectivity 2>/dev/null | grep -q 'VALIDATED'; then\n\
                         NEED_BOUNCE=0\n\
                         break\n\
                     fi\n\
                 fi\n\
                 sleep 1\n\
             done\n\
             if [ \"$NEED_BOUNCE\" = \"1\" ]; then\n\
                 ip link set eth0 down 2>/dev/null || true\n\
                 sleep 2\n\
                 ip link set eth0 mtu 1400 up 2>/dev/null || true\n\
             fi\n\
         fi\n\
         mkdir -p /data/misc/baize 2>/dev/null || true\n\
         STAMP=/data/misc/baize/.slimmed_v2\n\
         if [ -f \"$STAMP\" ]; then\n\
             exit 0\n\
         fi\n\
         for pkg in \\\n",
    );
    for pkg in BLOAT_SYSTEM_PACKAGES {
        s.push_str("             ");
        s.push_str(pkg);
        s.push_str(" \\\n");
    }
    s.push_str(
        "         ; do\n\
             pm disable-user --user 0 \"$pkg\" >/dev/null 2>&1 || true\n\
         done\n\
         echo 2 > \"$STAMP\"\n",
    );
    s
}

/// Generate root-UID post-activation cleanup script (`/vendor/bin/baize-android-post-capsule.sh`):
/// disables `CAPSULE_REPLACED_PACKAGES` (`com.android.launcher3`, `com.android.inputmethod.latin`)
/// STRICTLY AFTER `baize-android-capsule-activate.sh` has activated `BaizeHomeActivity` & `BaizeImeService`.
pub fn generate_baize_post_capsule_script() -> String {
    let mut s = format!(
        "#!/system/bin/sh\n\
         # Generated by aginx-android — disable replaced Android shell pkgs ONLY after BaizeCapsule is active\n\
         if ! pm path {pkg} >/dev/null 2>&1; then\n\
             exit 0\n\
         fi\n\
         if ! grep -q '{ime}' /data/system/users/0/settings_secure.xml 2>/dev/null; then\n\
             exit 0\n\
         fi\n\
         for pkg in \\\n",
        pkg = CAPSULE_PKG,
        ime = CAPSULE_IME_ID,
    );
    for pkg in CAPSULE_REPLACED_PACKAGES {
        s.push_str("             ");
        s.push_str(pkg);
        s.push_str(" \\\n");
    }
    s.push_str(
        "         ; do\n\
             pm disable-user --user 0 \"$pkg\" >/dev/null 2>&1 || true\n\
         done\n",
    );
    s
}

/// Generate container ALSA override routing Waydroid's `audio.primary.waydroid.so`
/// (`pcm.pulse`) directly into our zero-daemon host audio FIFO (`/run/xdg/audio.fifo`).
pub fn generate_baize_asound_conf() -> &'static str {
    "# Generated by aginx-android (M3 zero-daemon ALSA -> host audio.fifo bridge)\n\
     pcm.!pulse {\n\
         type plug\n\
         slave {\n\
             pcm {\n\
                 type file\n\
                 slave.pcm \"null\"\n\
                 file \"/run/xdg/audio.fifo\"\n\
                 format \"raw\"\n\
             }\n\
             format S16_LE\n\
             rate 48000\n\
             channels 2\n\
         }\n\
     }\n\
     ctl.!pulse {\n\
         type null\n\
     }\n\
     pcm.!default {\n\
         type asym\n\
         playback.pcm \"pulse\"\n\
         capture.pcm \"null\"\n\
     }\n"
}

/// Minimal Android init `.rc` overlay injected under `/vendor/etc/init/baize_sandbox.rc`:
/// - Hides host physical `/dev/input/event*` from Android `InputFlinger` so Android never
///   steals touches while in background (all touches flow cleanly via Wayland `wl_touch`).
/// - Stops unused container HALs (RIL/BT/NFC) and runs one-time bloat trim script on boot.
/// - Sets DNS & TCP `adbd` on the private container veth (`192.168.240.2:5555`).
pub fn generate_baize_init_rc(cfg: &ContainerConfig) -> String {
    let post_fs_adb = if cfg.adb_port > 0 {
        format!(
            "    setprop service.adb.tcp.port {}\n    setprop ro.adb.secure 0\n",
            cfg.adb_port
        )
    } else {
        "    setprop service.adb.tcp.port -1\n    stop adbd\n".to_string()
    };
    let boot_complete_adb = if cfg.adb_port > 0 {
        format!(
            "    setprop service.adb.tcp.port {}\n    start adbd\n",
            cfg.adb_port
        )
    } else {
        "    stop adbd\n".to_string()
    };
    format!(
        "# Generated by aginx-android\n\
         on boot\n\
             exec -- /system/bin/sh -c \"chmod 0000 /dev/input/event* 2>/dev/null || true\"\n\
             chmod 0666 /dev/input/wl_touch_events\n\
             setprop net.dns1 223.5.5.5\n\
             setprop net.dns2 8.8.8.8\n\
             stop ril-daemon\n\
             stop bluetooth-1-0\n\
             stop nfc_hal_service\n\
         \n\
         on post-fs-data\n\
         {post_fs_adb}\
             setprop net.dns1 223.5.5.5\n\
             setprop net.dns2 8.8.8.8\n\
         \n\
         on property:sys.boot_completed=1\n\
             exec - shell shell -- /system/bin/sh /vendor/bin/baize-android-settings.sh\n\
             exec -- /system/bin/sh /vendor/bin/baize-android-slim.sh\n\
             exec - shell shell -- /system/bin/sh /vendor/bin/baize-android-capsule-activate.sh\n\
             exec -- /system/bin/sh /vendor/bin/baize-android-post-capsule.sh\n\
         {boot_complete_adb}",
        post_fs_adb = post_fs_adb,
        boot_complete_adb = boot_complete_adb,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_fake_ext4(path: &Path) {
        let mut buf = vec![0u8; 8192];
        buf[EXT4_MAGIC_OFFSET as usize] = EXT4_SUPER_MAGIC[0];
        buf[EXT4_MAGIC_OFFSET as usize + 1] = EXT4_SUPER_MAGIC[1];
        fs::write(path, buf).unwrap();
    }

    #[test]
    fn ext4_validation_accepts_valid_and_rejects_sparse_zip_or_html() {
        let dir = std::env::temp_dir().join(format!("baize-android-img-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let good = dir.join("system.img");
        write_fake_ext4(&good);
        assert_eq!(validate_ext4_image(&good).unwrap(), 8192);

        // Negative 1: HTML 404 page
        let html = dir.join("bad.img");
        fs::write(&html, vec![b'<'; 8192]).unwrap();
        assert!(validate_ext4_image(&html).is_err());

        // Negative 2: ZIP archive
        let zip = dir.join("zip.img");
        let mut z = vec![0u8; 8192];
        z[0] = b'P';
        z[1] = b'K';
        fs::write(&zip, z).unwrap();
        assert!(validate_ext4_image(&zip).unwrap_err().to_string().contains("ZIP"));

        // Negative 3: Android sparse image
        let sparse = dir.join("sparse.img");
        let mut s = vec![0u8; 8192];
        s[..4].copy_from_slice(&[0x3A, 0xFF, 0x26, 0xED]);
        fs::write(&sparse, s).unwrap();
        assert!(validate_ext4_image(&sparse).unwrap_err().to_string().contains("sparse"));

        // Positive: init_images stages valid pair & props reflect headless vs wayland modes
        let ven = dir.join("vendor.img");
        write_fake_ext4(&ven);
        let cfg = ContainerConfig {
            state_dir: dir.join("state"),
            data_dir: dir.join("data"),
            run_dir: dir.join("run"),
            ..Default::default()
        };
        let (sl, vl) = init_images(&cfg, &good, &ven, false).unwrap();
        assert_eq!(sl, 8192);
        assert_eq!(vl, 8192);
        assert!(cfg.state_dir.join("images/system.img").is_file());
        assert!(cfg.data_dir.is_dir());

        let props_sw = generate_baize_props_with_hw_gpu(&cfg, false);
        assert!(props_sw.contains("ro.hardware.gralloc=default"));
        assert!(props_sw.contains("ro.hardware.vulkan=pastel"));
        assert!(props_sw.contains("service.adb.tcp.port=-1"));
        assert!(!props_sw.contains("ro.adb.secure=0"));
        let props_hw = generate_baize_props_with_hw_gpu(&cfg, true);
        assert!(props_hw.contains("ro.hardware.vulkan=turnip"));
        assert!(props_hw.contains("ro.hardware.egl=angle"));
        assert!(props_hw.contains("qemu.hw.mainkeys=1"));
        assert!(props_hw.contains("persist.sys.locale=zh-CN"));
        assert!(props_hw.contains("ro.radio.noril=yes"));
        let asound = generate_baize_asound_conf();
        assert!(asound.contains("pcm.!pulse"));
        assert!(asound.contains("/run/xdg/audio.fifo"));
        let rc = generate_baize_init_rc(&cfg);
        assert!(rc.contains("stop adbd"));
        assert!(!rc.contains("start adbd"));
        let mut adb_cfg = cfg.clone();
        adb_cfg.adb_port = 5555;
        assert!(generate_baize_props_with_hw_gpu(&adb_cfg, false).contains("service.adb.tcp.port=5555"));
        assert!(generate_baize_init_rc(&adb_cfg).contains("start adbd"));
        assert!(rc.contains("exec - shell shell -- /system/bin/sh /vendor/bin/baize-android-settings.sh"));
        assert!(rc.contains("/vendor/bin/baize-android-slim.sh"));
        assert!(rc.contains("exec - shell shell -- /system/bin/sh /vendor/bin/baize-android-capsule-activate.sh"));
        assert!(rc.contains("/vendor/bin/baize-android-post-capsule.sh"));
        let settings_sh = generate_baize_settings_script();
        assert!(settings_sh.contains("captive_portal_mode 0"));
        assert!(settings_sh.contains("captive_portal_https_url https://connect.rom.miui.com/generate_204"));
        assert!(settings_sh.contains("window_animation_scale 0"));
        let cap_sh = generate_baize_capsule_activate_script();
        assert!(cap_sh.contains(CAPSULE_HOME_ACTIVITY));
        assert!(cap_sh.contains(CAPSULE_NOTIF_LISTENER));
        assert!(cap_sh.contains(CAPSULE_IME_ID));
        assert!(cap_sh.contains(".baize_capsule_sha"));
        let slim = generate_baize_slim_script();
        assert!(slim.contains("com.stevesoltys.seedvault"));
        assert!(slim.contains("org.lineageos.waydroidupdater"));
        assert!(slim.contains("com.android.dynsystem"));
        // Replaced shell packages must NOT be disabled before capsule-activate runs
        assert!(!slim.contains("com.android.launcher3"));
        assert!(!slim.contains("com.android.inputmethod.latin"));
        assert!(!slim.contains("com.android.se"));
        let post_cap = generate_baize_post_capsule_script();
        assert!(post_cap.contains(CAPSULE_IME_ID));
        assert!(post_cap.contains("com.android.launcher3"));
        assert!(post_cap.contains("com.android.inputmethod.latin"));
        // Negative: critical Android system packages MUST NOT be in bloat disable list
        assert!(!slim.contains("com.android.systemui"));
        assert!(!slim.contains("com.android.settings"));
        assert!(!slim.contains("com.android.webview"));
        assert!(!slim.contains("com.android.permissioncontroller"));

        // M3 GPU binary patchers: positive (exact pattern -> patched + idempotent) & negative (garbage -> false)
        let mut g_ok = vec![
            0x00, 0x00, 0x29, 0x05, 0x00, 0x91, 0x4a, 0x05, 0x00, 0x91,
            0x39, 0xf9, 0x7f, 0x92, 0x49, 0xf9, 0x7f, 0x92, 0xff,
        ];
        assert!(patch_gralloc_default_align64(&mut g_ok));
        assert!(patch_gralloc_default_align64(&mut g_ok)); // idempotent
        assert_eq!(&g_ok[2..6], &[0x29, 0xfd, 0x00, 0x91]);
        let mut g_bad = vec![0u8; 64];
        assert!(!patch_gralloc_default_align64(&mut g_bad));

        let mut t_ok = vec![
            0x69, 0x36, 0x00, 0xb9, 0x6b, 0x16, 0x00, 0xb9,
            0x0b, 0xe0, 0xff, 0x92, 0x49, 0x09, 0x40, 0xb9,
            0x6b, 0x06, 0x00, 0xf9,
        ];
        assert!(patch_turnip_fallback_gralloc_linear(&mut t_ok));
        assert!(patch_turnip_fallback_gralloc_linear(&mut t_ok)); // idempotent
        assert_eq!(&t_ok[8..12], &[0xeb, 0x03, 0x1f, 0xaa]);
        let mut t_bad = vec![0u8; 64];
        assert!(!patch_turnip_fallback_gralloc_linear(&mut t_bad));

        let alloc_rc = "service vendor.gralloc-2-0 /vendor/bin/hw/android.hardware.graphics.allocator@2.0-service\n    class hal\n";
        let patched_rc = inject_allocator_ion_preload_rc(alloc_rc);
        assert!(patched_rc.contains("setenv LD_PRELOAD /vendor/lib64/libbaize_ion_ashmem.so"));
        assert_eq!(inject_allocator_ion_preload_rc(&patched_rc), patched_rc);

        // Native Baize Minimal Android Runtime metadata detection (positive + negative)
        let ven_meta_dir = dir.join("ven_meta");
        fs::create_dir_all(ven_meta_dir.join("etc")).unwrap();
        assert!(read_baize_runtime_meta(&ven_meta_dir).is_none());
        fs::write(
            ven_meta_dir.join("etc/baize-runtime.json"),
            r#"{"runtime":"other-rom","version":"0.1"}"#,
        )
        .unwrap();
        assert!(read_baize_runtime_meta(&ven_meta_dir).is_none());
        fs::write(
            ven_meta_dir.join("etc/baize-runtime.json"),
            r#"{"runtime":"baize-android-runtime","version":"1.0.0","android_api":33,"abi":"arm64-v8a","pure_64bit":true,"native_gralloc_align64":true,"native_gralloc_ion":true,"native_audio_fifo":true,"native_baize_clip":true}"#,
        )
        .unwrap();
        let meta = read_baize_runtime_meta(&ven_meta_dir).unwrap();
        assert_eq!(meta.version, "1.0.0");
        assert!(meta.pure_64bit && meta.native_gralloc_align64 && meta.native_gralloc_ion);
        assert!(meta.native_audio_fifo && meta.native_baize_clip);

        // Pure-64-bit VINTF OMX strip: removes missing OMX block and preserves neighboring HALs
        let vintf = "<manifest>\n    <hal format=\"hidl\">\n        <name>android.hardware.light</name>\n    </hal>\n    <hal format=\"hidl\">\n        <name>android.hardware.media.omx</name>\n        <interface><name>IOmxStore</name></interface>\n    </hal>\n    <hal format=\"hidl\">\n        <name>vendor.waydroid.display</name>\n    </hal>\n</manifest>\n";
        let stripped = strip_missing_omx_from_vintf_manifest(vintf);
        assert!(!stripped.contains("android.hardware.media.omx"));
        assert!(stripped.contains("android.hardware.light"));
        assert!(stripped.contains("vendor.waydroid.display"));
        // Negative: already-clean manifest is unchanged
        assert_eq!(strip_missing_omx_from_vintf_manifest(&stripped), stripped);

        // Legacy 91-byte PROP_VALUE_MAX clamping: positive (clamps >91 bytes & pins missing ro.build.fingerprint)
        let long_props = "ro.build.display.id=lineage_waydroid_arm64_only-userdebug 13 TQ3A.230901.001 eng.builder.20270102.091657 test-keys\n\
                          ro.system.build.fingerprint=Baize/lineage_waydroid_arm64_only/waydroid_arm64_only:13/TQ3A.230901.001/eng.builder.20270102.091657:userdebug/test-keys\n\
                          ro.build.version.incremental=eng.builder.20270102.091657\n\
                          ro.product.model=Baize Android Runtime (arm64)\n";
        let (clamped, changed) = clamp_long_build_props(long_props);
        assert!(changed);
        assert!(clamped.contains("ro.build.fingerprint=Baize/baize_arm64/baize:13/TQ3A.230901.001/1.0.0:userdebug/test-keys"));
        assert!(clamped.contains("ro.build.version.incremental=1.0.0"));
        for line in clamped.lines() {
            let (_, v) = line.split_once('=').unwrap();
            assert!(v.len() <= 91, "still >91 bytes: {line}");
        }
        assert!(clamped.contains("ro.product.model=Baize Android Runtime (arm64)"));
        let (_, changed_again) = clamp_long_build_props(&clamped);
        assert!(!changed_again);

        let _ = fs::remove_dir_all(&dir);
    }
}
