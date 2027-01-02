//! Linux container lifecycle for `aginx-android` (M1):
//! - Loop-mounts `system.img` & `vendor.img` (ro) + `overlayfs` rootfs + persistent `/home/android/data`
//! - Allocates isolated `veth` pair (`192.168.240.1/24` <-> `192.168.240.2/24`) + NAT
//! - Clones Android `/system/bin/init` into fresh `PID|MNT|UTS|IPC|NET` namespaces (PID 1!)
//! - Pivots root, mounts private `/proc`, `/sys`, `/dev/pts`, and private `/dev/binderfs`
//!   (allocating `binder`, `hwbinder`, `vndbinder` via `BINDER_CTL_ADD` ioctl)
//! - Supports `cgroup v2` zero-power `freeze` / `thaw`, `stop`, `status`, and `exec` via `setns`.

use serde::{Deserialize, Serialize};

use crate::images::{BaizeRuntimeMeta, ContainerConfig};

#[allow(dead_code)]
pub const HOST_VETH: &str = "baize-an0";
#[allow(dead_code)]
pub const GUEST_VETH: &str = "eth0";
#[allow(dead_code)]
pub const HOST_IP_CIDR: &str = "192.168.240.1/24";
#[allow(dead_code)]
pub const GUEST_IP_CIDR: &str = "192.168.240.2/24";
#[allow(dead_code)]
pub const HOST_IP: &str = "192.168.240.1";
pub const GUEST_IP: &str = "192.168.240.2";
#[allow(dead_code)]
pub const GUEST_DHCP_END_IP: &str = "192.168.240.50";
#[allow(dead_code)]
pub const CONTAINER_MTU: &str = "1400";
#[allow(dead_code)]
pub const CGROUP_NAME: &str = "baize-android";

/// Extract up to 2 valid IPv4 nameservers from host `/etc/resolv.conf` (ignoring loopback
/// `127.*` addresses unreachable from inside the container netns) and append reliable China
/// public DNS fallbacks (`223.5.5.5`, `119.29.29.29`).
pub fn resolve_container_dns_servers(resolv_conf: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in resolv_conf.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if let Some(ip) = line.strip_prefix("nameserver").map(str::trim) {
            if let Ok(addr) = ip.parse::<std::net::Ipv4Addr>() {
                if !addr.is_loopback() && !addr.is_unspecified() {
                    let s = addr.to_string();
                    if !out.contains(&s) && out.len() < 2 {
                        out.push(s);
                    }
                }
            }
        }
    }
    for fb in ["223.5.5.5", "119.29.29.29"] {
        if out.len() >= 3 {
            break;
        }
        if !out.iter().any(|s| s == fb) {
            out.push(fb.to_string());
        }
    }
    out
}

/// Parse Android `init`-style `export KEY VALUE` lines (from `/init.environ.rc` and
/// Android 13's `/data/system/environ/classpath` containing `BOOTCLASSPATH`).
pub(crate) fn merge_android_environ_lines(pairs: &mut Vec<(String, String)>, raw: &str) {
    for line in raw.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("export ") {
            let mut parts = rest.split_whitespace();
            if let (Some(k), Some(v)) = (parts.next(), parts.next()) {
                if !k.is_empty() && !v.is_empty() {
                    if let Some(existing) = pairs.iter_mut().find(|(ek, _)| ek == k) {
                        existing.1 = v.to_string();
                    } else {
                        pairs.push((k.to_string(), v.to_string()));
                    }
                }
            }
        }
    }
}

/// Bitmask of low-32 Linux capabilities forbidden inside the Android container:
/// `CAP_SYS_MODULE` (16), `CAP_SYS_RAWIO` (17), `CAP_SYS_BOOT` (22), `CAP_SYS_TIME` (25).
pub fn forbidden_cap_mask_lo() -> u32 {
    (1u32 << 16) | (1u32 << 17) | (1u32 << 22) | (1u32 << 25)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerStatus {
    pub state: String, // "running" | "frozen" | "stopped"
    pub init_pid: Option<i32>,
    pub adb_endpoint: String,
    pub memory_bytes: Option<u64>,
    pub data_dir: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime: Option<BaizeRuntimeMeta>,
}

/// Parse `com.baize.capsule`'s Linux app UID from Android's `/data/system/packages.list`
/// (line format: `<pkg> <uid> ...`). Used to enforce kernel `SO_PEERCRED` auth on host UDS.
pub fn parse_capsule_uid_from_packages_list(raw: &str) -> Option<u32> {
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() == Some(crate::images::CAPSULE_PKG) {
            if let Some(uid) = parts.next().and_then(|s| s.parse::<u32>().ok()) {
                if uid >= 10_000 {
                    return Some(uid);
                }
            }
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapsuleSetupReport {
    pub ok: bool,
    pub apk_bytes: usize,
    pub package: String,
    pub capsule_uid: Option<u32>,
    pub home_activity: String,
    pub notif_listener_active: bool,
    pub default_ime: String,
    pub disabled_count: usize,
}

#[cfg(target_os = "linux")]
mod linux_impl {
    use super::*;
    use crate::images::{
        clamp_long_build_props, detect_host_turnip_kgsl, generate_baize_asound_conf,
        generate_baize_capsule_activate_script, generate_baize_init_rc,
        generate_baize_post_capsule_script, generate_baize_props_with_hw_gpu,
        generate_baize_settings_script, generate_baize_slim_script,
        inject_allocator_ion_preload_rc, patch_gralloc_default_align64,
        patch_turnip_fallback_gralloc_linear, read_baize_runtime_meta,
        strip_missing_omx_from_vintf_manifest, validate_ext4_image, BLOAT_SYSTEM_PACKAGES,
        CAPSULE_HOME_ACTIVITY, CAPSULE_IME_ID, CAPSULE_PKG, CAPSULE_REPLACED_PACKAGES,
    };
    use crate::preflight::run_preflight;
    use anyhow::{anyhow, bail, Context, Result};
    use std::ffi::CString;
    use std::fs::{self, File, OpenOptions};
    use std::io::{Read, Write};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::io::AsRawFd;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::Duration;

    // Linux `BINDER_CTL_ADD` ioctl: `_IOWR('b', 1, struct binderfs_device)`
    // `struct binderfs_device { char name[256]; __u32 major; __u32 minor; }` = 264 bytes
    // `_IOWR('b', 1, 264)` = (3 << 30) | (264 << 16) | (0x62 << 8) | 1 = 0xC108_6201
    const BINDER_CTL_ADD: libc::c_ulong = 0xC108_6201;

    #[repr(C)]
    struct BinderfsDevice {
        name: [u8; 256],
        major: u32,
        minor: u32,
    }

    // Linux capability drop (v3 ABI) so Android PID 1 can NEVER reboot/poweroff the host,
    // load kernel modules, mutate host RTC, or touch raw I/O even if a critical Android
    // service crashes 4x and Android `init` invokes `reboot("bootloader")`.
    const LINUX_CAPABILITY_VERSION_3: u32 = 0x2008_0522;
    const CAP_SYS_MODULE: u32 = 16;
    const CAP_SYS_RAWIO: u32 = 17;
    const CAP_SYS_BOOT: u32 = 22;
    const CAP_SYS_TIME: u32 = 25;
    const FORBIDDEN_CAPS: [u32; 4] = [CAP_SYS_MODULE, CAP_SYS_RAWIO, CAP_SYS_BOOT, CAP_SYS_TIME];

    #[repr(C)]
    struct CapUserHeader {
        version: u32,
        pid: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CapUserData {
        effective: u32,
        permitted: u32,
        inheritable: u32,
    }

    fn drop_host_dangerous_caps() {
        for cap in FORBIDDEN_CAPS {
            unsafe {
                libc::prctl(libc::PR_CAPBSET_DROP, cap as libc::c_ulong, 0, 0, 0);
            }
        }
        let mut hdr = CapUserHeader {
            version: LINUX_CAPABILITY_VERSION_3,
            pid: 0,
        };
        let mut data = [CapUserData::default(); 2];
        let rc = unsafe { libc::syscall(libc::SYS_capget, &mut hdr as *mut _, data.as_mut_ptr()) };
        if rc == 0 {
            let mask0 = super::forbidden_cap_mask_lo();
            data[0].effective &= !mask0;
            data[0].permitted &= !mask0;
            data[0].inheritable &= !mask0;
            let _ = unsafe { libc::syscall(libc::SYS_capset, &mut hdr as *mut _, data.as_ptr()) };
        }
    }

    fn cstr(s: &str) -> Result<CString> {
        CString::new(s).map_err(|e| anyhow!("invalid C string {s:?}: {e}"))
    }

    fn cpath(p: &Path) -> Result<CString> {
        CString::new(p.as_os_str().as_bytes())
            .map_err(|e| anyhow!("invalid C path {}: {e}", p.display()))
    }

    fn mount_call(
        src: Option<&str>,
        target: &Path,
        fstype: Option<&str>,
        flags: libc::c_ulong,
        data: Option<&str>,
    ) -> Result<()> {
        let c_src = src.map(cstr).transpose()?;
        let c_tgt = cpath(target)?;
        let c_fs = fstype.map(cstr).transpose()?;
        let c_data = data.map(cstr).transpose()?;
        let rc = unsafe {
            libc::mount(
                c_src.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                c_tgt.as_ptr(),
                c_fs.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                flags,
                c_data
                    .as_ref()
                    .map_or(std::ptr::null(), |s| s.as_ptr() as *const libc::c_void),
            )
        };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            bail!(
                "mount({src:?} -> {}, fs={fstype:?}, flags={flags:#x}) failed: {err}",
                target.display()
            );
        }
        Ok(())
    }

    fn run_cmd(prog: &str, args: &[&str]) -> Result<String> {
        let out = Command::new(prog)
            .args(args)
            .output()
            .with_context(|| format!("spawn {prog} {args:?}"))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            bail!(
                "{prog} {} failed ({}): {} {}",
                args.join(" "),
                out.status,
                stderr,
                stdout
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    fn pid_file(cfg: &ContainerConfig) -> PathBuf {
        cfg.run_dir.join("init.pid")
    }

    fn wayland_pid_file(cfg: &ContainerConfig) -> PathBuf {
        cfg.run_dir.join("wayland.pid")
    }

    fn touch_fifo_host_path(cfg: &ContainerConfig) -> PathBuf {
        cfg.run_dir.join("input-fifos/wl_touch_events")
    }

    fn spawn_wayland_bridge(cfg: &ContainerConfig) -> Result<()> {
        let xdg_dir = cfg.run_dir.join("xdg");
        fs::create_dir_all(&xdg_dir)?;
        let _ = fs::set_permissions(&xdg_dir, fs::Permissions::from_mode(0o777));
        let sock = xdg_dir.join("wayland-0");
        let fb = cfg.run_dir.join("fb.bin");
        let input_sock = cfg.run_dir.join("input.sock");
        let touch_fifo = touch_fifo_host_path(cfg);
        let _ = fs::remove_file(&sock);

        let exe = std::env::current_exe().context("resolve current_exe for wayland-bridge")?;
        let child = Command::new(exe)
            .args([
                "wayland-bridge",
                "--socket",
                &sock.to_string_lossy(),
                "--fb",
                &fb.to_string_lossy(),
                "--input-sock",
                &input_sock.to_string_lossy(),
                "--touch-fifo",
                &touch_fifo.to_string_lossy(),
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .context("spawn aginx-android wayland-bridge")?;
        fs::write(wayland_pid_file(cfg), format!("{}\n", child.id()))?;

        for _ in 0..50 {
            if sock.exists() && fb.exists() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        bail!("wayland-bridge did not create {}", sock.display());
    }

    fn stop_wayland_bridge(cfg: &ContainerConfig) {
        if let Ok(raw) = fs::read_to_string(wayland_pid_file(cfg)) {
            if let Ok(pid) = raw.trim().parse::<i32>() {
                if pid > 1 {
                    unsafe {
                        libc::kill(pid, libc::SIGTERM);
                    }
                }
            }
            let _ = fs::remove_file(wayland_pid_file(cfg));
        }
        let _ = fs::remove_file(cfg.run_dir.join("input.sock"));
        let _ = fs::remove_file(cfg.run_dir.join("fb.bin"));
    }

    fn loops_file(cfg: &ContainerConfig) -> PathBuf {
        cfg.run_dir.join("loops.txt")
    }

    fn cgroup_v2_root(cfg: &ContainerConfig) -> PathBuf {
        cfg.run_dir.join("cgroup2")
    }

    fn cgroup_v2_dir(cfg: &ContainerConfig) -> PathBuf {
        if Path::new("/sys/fs/cgroup/cgroup.procs").exists() {
            PathBuf::from("/sys/fs/cgroup").join(CGROUP_NAME)
        } else {
            cgroup_v2_root(cfg).join(CGROUP_NAME)
        }
    }

    fn cgroup_v1_freezer_root(cfg: &ContainerConfig) -> PathBuf {
        cfg.run_dir.join("cgroup-freezer")
    }

    fn cgroup_v1_freezer_dir(cfg: &ContainerConfig) -> PathBuf {
        cgroup_v1_freezer_root(cfg).join(CGROUP_NAME)
    }

    fn ensure_freezer_cgroup_mounted(cfg: &ContainerConfig) {
        // 1. Prefer host-mounted cgroup v2 if visible inside current root
        if Path::new("/sys/fs/cgroup/cgroup.procs").exists() {
            let d = PathBuf::from("/sys/fs/cgroup").join(CGROUP_NAME);
            let _ = fs::create_dir_all(&d);
            if d.join("cgroup.freeze").exists() {
                return;
            }
        }
        // 2. In chroot (`pmos-ride` /baize), `/sys/fs/cgroup` may be empty even when the kernel
        //    supports cgroup2 — mount cgroup2 privately under `run_dir/cgroup2`.
        let priv_v2 = cgroup_v2_root(cfg);
        if !priv_v2.join("cgroup.procs").exists() {
            let _ = fs::create_dir_all(&priv_v2);
            let _ = mount_call(Some("cgroup2"), &priv_v2, Some("cgroup2"), 0, None);
        }
        if priv_v2.join("cgroup.procs").exists() {
            let d = priv_v2.join(CGROUP_NAME);
            let _ = fs::create_dir_all(&d);
            if d.join("cgroup.freeze").exists() {
                return;
            }
        }
        // 3. Linux 4.19 (Pixel 5) ships cgroup v1 `freezer`: mount privately under run_dir.
        let v1_root = cgroup_v1_freezer_root(cfg);
        if !v1_root.join("tasks").exists() {
            let _ = fs::create_dir_all(&v1_root);
            let _ = mount_call(Some("freezer"), &v1_root, Some("cgroup"), 0, Some("freezer"));
        }
        let _ = fs::create_dir_all(cgroup_v1_freezer_dir(cfg));
    }

    fn read_alive_pid(cfg: &ContainerConfig) -> Option<i32> {
        let raw = fs::read_to_string(pid_file(cfg)).ok()?;
        let pid: i32 = raw.trim().parse().ok()?;
        if pid <= 1 {
            return None;
        }
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // Format: "<pid> (<comm>) <state> ..."; parse after the last ')' so spaces in comm are safe.
        let after_comm = stat.rsplit_once(')')?.1.trim_start();
        let state = after_comm.chars().next()?;
        if matches!(state, 'Z' | 'X' | 'x') {
            return None;
        }
        Some(pid)
    }

    #[repr(C)]
    struct LoopInfo64 {
        lo_device: u64,
        lo_inode: u64,
        lo_rdevice: u64,
        lo_offset: u64,
        lo_sizelimit: u64,
        lo_number: u32,
        lo_encrypt_type: u32,
        lo_encrypt_key_size: u32,
        lo_flags: u32,
        lo_file_name: [u8; 64],
        lo_crypt_name: [u8; 64],
        lo_encrypt_key: [u8; 32],
        lo_init: [u64; 2],
    }

    const LOOP_SET_FD: libc::c_ulong = 0x4C00;
    const LOOP_CLR_FD: libc::c_ulong = 0x4C01;
    const LOOP_SET_STATUS64: libc::c_ulong = 0x4C04;
    const LOOP_CTL_GET_FREE: libc::c_ulong = 0x4C82;
    const LO_FLAGS_READ_ONLY: u32 = 1;

    /// Pure-Rust loop device attachment via `/dev/loop-control` + `LOOP_SET_FD` ioctl
    /// (zero dependency on external `losetup` binary inside chroot/BusyBox environments).
    fn attach_loop_ioctl(img: &Path, readonly: bool) -> Result<String> {
        let ctrl = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/loop-control")
            .context("open /dev/loop-control")?;
        let idx = unsafe { libc::ioctl(ctrl.as_raw_fd(), LOOP_CTL_GET_FREE as libc::Ioctl) };
        if idx < 0 {
            bail!(
                "LOOP_CTL_GET_FREE failed: {}",
                std::io::Error::last_os_error()
            );
        }
        let dev_path = format!("/dev/loop{idx}");
        if !Path::new(&dev_path).exists() {
            if let Ok(cp) = cpath(Path::new(&dev_path)) {
                unsafe {
                    let dev = libc::makedev(7, idx as u32);
                    libc::mknod(cp.as_ptr(), libc::S_IFBLK | 0o660, dev);
                }
            }
        }
        let loop_fd = OpenOptions::new()
            .read(true)
            .write(!readonly)
            .open(&dev_path)
            .or_else(|_| OpenOptions::new().read(true).write(true).open(&dev_path))
            .with_context(|| format!("open {dev_path}"))?;
        let img_fd = OpenOptions::new()
            .read(true)
            .write(!readonly)
            .open(img)
            .with_context(|| format!("open loop backing image {}", img.display()))?;

        let rc = unsafe {
            libc::ioctl(
                loop_fd.as_raw_fd(),
                LOOP_SET_FD as libc::Ioctl,
                img_fd.as_raw_fd(),
            )
        };
        if rc != 0 {
            bail!(
                "LOOP_SET_FD({dev_path}, {}) failed: {}",
                img.display(),
                std::io::Error::last_os_error()
            );
        }
        let mut info: LoopInfo64 = unsafe { std::mem::zeroed() };
        if readonly {
            info.lo_flags = LO_FLAGS_READ_ONLY;
        }
        let name_bytes = img.as_os_str().as_bytes();
        let n = name_bytes.len().min(63);
        info.lo_file_name[..n].copy_from_slice(&name_bytes[..n]);
        let _ = unsafe {
            libc::ioctl(
                loop_fd.as_raw_fd(),
                LOOP_SET_STATUS64 as libc::Ioctl,
                &info as *const LoopInfo64,
            )
        };
        Ok(dev_path)
    }

    fn detach_loop_dev(dev: &str) {
        if let Ok(f) = OpenOptions::new().read(true).write(true).open(dev)
            .or_else(|_| OpenOptions::new().read(true).open(dev))
        {
            let rc = unsafe { libc::ioctl(f.as_raw_fd(), LOOP_CLR_FD as libc::Ioctl, 0) };
            if rc == 0 {
                return;
            }
        }
        let _ = Command::new("losetup").args(["-d", dev]).status();
    }

    fn attach_loop_ro(img: &Path) -> Result<String> {
        if let Ok(dev) = attach_loop_ioctl(img, true) {
            return Ok(dev);
        }
        let img_s = img.to_string_lossy();
        let dev = run_cmd("losetup", &["-f"])?;
        if dev.is_empty() {
            bail!("losetup -f returned empty device path");
        }
        if run_cmd("losetup", &["-r", &dev, &img_s]).is_err() {
            run_cmd("losetup", &[&dev, &img_s])?;
        }
        Ok(dev)
    }

    fn attach_loop_rw(img: &Path) -> Result<String> {
        if let Ok(dev) = attach_loop_ioctl(img, false) {
            return Ok(dev);
        }
        let img_s = img.to_string_lossy();
        let dev = run_cmd("losetup", &["-f"])?;
        if dev.is_empty() {
            bail!("losetup -f returned empty device path");
        }
        run_cmd("losetup", &[&dev, &img_s])?;
        Ok(dev)
    }

    /// Persistent sparse ext4 image (`/home/android/userdata.img`) so Android multi-UID
    /// (`1000`, `u0_a*`) permissions & xattrs survive host reboots and `rcS` `chown -R 0:0 /home`.
    pub fn userdata_img_path(cfg: &ContainerConfig) -> PathBuf {
        cfg.data_dir
            .parent()
            .unwrap_or(&cfg.data_dir)
            .join("userdata.img")
    }

    fn ensure_userdata_ext4(img: &Path) -> Result<()> {
        if img.is_file() && validate_ext4_image(img).is_ok() {
            return Ok(());
        }
        if let Some(p) = img.parent() {
            fs::create_dir_all(p)?;
        }
        let tmp = img.with_extension("img.tmp");
        let _ = fs::remove_file(&tmp);

        // Prefer real e2fsprogs `mke2fs`/`mkfs.ext4` when installed; otherwise inflate our
        // embedded 27 KB gzipped 16 GiB sparse ext4 template (zero `e2fsprogs` dependency!).
        let tmp_s = tmp.to_string_lossy().to_string();
        let ext_res = if Path::new("/system_a/system/bin/mke2fs").exists() {
            let f = File::create(&tmp)?;
            f.set_len(16u64 * 1024 * 1024 * 1024)?;
            drop(f);
            Command::new("/system_a/system/bin/mke2fs")
                .env(
                    "LD_LIBRARY_PATH",
                    "/system_a/system/lib64:/system_a/system/lib64/bootstrap",
                )
                .args(["-t", "ext4", "-F", "-q", "-L", "baize-adata", &tmp_s])
                .status()
                .map_err(|e| anyhow!("mke2fs: {e}"))
                .and_then(|s| if s.success() { Ok(()) } else { bail!("mke2fs exit {s}") })
        } else if Path::new("/sbin/mkfs.ext4").exists() || Path::new("/usr/sbin/mkfs.ext4").exists() {
            let f = File::create(&tmp)?;
            f.set_len(16u64 * 1024 * 1024 * 1024)?;
            drop(f);
            run_cmd("mkfs.ext4", &["-F", "-q", "-L", "baize-adata", &tmp_s]).map(|_| ())
        } else {
            crate::setup::inflate_sparse_ext4_template(
                crate::setup::EMPTY_USERDATA_EXT4_SPARSE_GZ,
                &tmp,
            )
        };
        if let Err(e) = ext_res {
            let _ = fs::remove_file(&tmp);
            // Final fallback: inflate embedded template even if host mkfs failed
            crate::setup::inflate_sparse_ext4_template(
                crate::setup::EMPTY_USERDATA_EXT4_SPARSE_GZ,
                &tmp,
            )
            .with_context(|| format!("format sparse userdata.img as ext4 (primary error: {e:#})"))?;
        }
        fs::rename(&tmp, img)?;
        Ok(())
    }

    fn detach_loops(cfg: &ContainerConfig) {
        if let Ok(raw) = fs::read_to_string(loops_file(cfg)) {
            for line in raw.lines() {
                let dev = line.trim();
                if !dev.is_empty() {
                    detach_loop_dev(dev);
                }
            }
            let _ = fs::remove_file(loops_file(cfg));
        }
    }

    fn umount_lazy(p: &Path) {
        if let Ok(cp) = cpath(p) {
            unsafe {
                libc::umount2(cp.as_ptr(), libc::MNT_DETACH);
            }
        }
    }

    fn bind_device_node(host_dev: &str, rootfs: &Path, rel_dev: &str) {
        let src = Path::new(host_dev);
        if !src.exists() {
            return;
        }
        let dst = rootfs.join("dev").join(rel_dev);
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if !dst.exists() {
            let _ = File::create(&dst);
        }
        let _ = mount_call(Some(host_dev), &dst, None, libc::MS_BIND, None);
    }

    /// Probe host static `/dev/{binder,hwbinder,vndbinder}` char device `st_rdev`s so kernels
    /// built with `CONFIG_ANDROID_BINDER_IPC=y` without `CONFIG_ANDROID_BINDERFS` (e.g. mainline
    /// postmarketOS/Nura 7.1 on OnePlus 6) still run the Android container cleanly.
    fn probe_static_binder_rdevs() -> Option<[(String, libc::dev_t); 3]> {
        use std::os::unix::fs::MetadataExt;
        let mut out = Vec::with_capacity(3);
        for name in ["binder", "hwbinder", "vndbinder"] {
            let p = PathBuf::from("/dev").join(name);
            let meta = fs::metadata(&p).ok()?;
            let mode = meta.mode();
            if (mode & libc::S_IFMT) != libc::S_IFCHR {
                return None;
            }
            out.push((name.to_string(), meta.rdev() as libc::dev_t));
        }
        out.try_into().ok()
    }

    fn setup_binderfs_in_container(static_rdevs: Option<&[(String, libc::dev_t); 3]>) -> Result<()> {
        let bdir = Path::new("/dev/binderfs");
        fs::create_dir_all(bdir)?;
        if mount_call(Some("binder"), bdir, Some("binder"), 0, None).is_ok() {
            let ctrl = OpenOptions::new()
                .read(true)
                .write(true)
                .open("/dev/binderfs/binder-control")
                .context("open /dev/binderfs/binder-control")?;
            for name in ["binder", "hwbinder", "vndbinder"] {
                let mut dev = BinderfsDevice {
                    name: [0u8; 256],
                    major: 0,
                    minor: 0,
                };
                let bytes = name.as_bytes();
                dev.name[..bytes.len()].copy_from_slice(bytes);
                let rc =
                    unsafe { libc::ioctl(ctrl.as_raw_fd(), BINDER_CTL_ADD as libc::Ioctl, &mut dev) };
                if rc != 0 {
                    let err = std::io::Error::last_os_error();
                    if err.raw_os_error() != Some(libc::EEXIST) {
                        bail!("BINDER_CTL_ADD({name}) failed: {err}");
                    }
                }
                let node = bdir.join(name);
                let _ = fs::set_permissions(&node, fs::Permissions::from_mode(0o666));
                let link = Path::new("/dev").join(name);
                let _ = fs::remove_file(&link);
                let _ = std::os::unix::fs::symlink(&node, &link);
            }
            return Ok(());
        }

        // Static binder fallback (CONFIG_ANDROID_BINDER_IPC=y without CONFIG_ANDROID_BINDERFS)
        let Some(rdevs) = static_rdevs else {
            bail!("binderfs mount failed and no static /dev/{{binder,hwbinder,vndbinder}} nodes available");
        };
        for (name, rdev) in rdevs {
            let dst = Path::new("/dev").join(name);
            let _ = fs::remove_file(&dst);
            let cp = cpath(&dst)?;
            let rc = unsafe { libc::mknod(cp.as_ptr(), libc::S_IFCHR | 0o666, *rdev) };
            if rc != 0 {
                bail!(
                    "mknod({}) failed: {}",
                    dst.display(),
                    std::io::Error::last_os_error()
                );
            }
            let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(0o666));
        }
        Ok(())
    }

    fn has_iptables_bin() -> bool {
        Path::new("/system_a/system/bin/iptables").exists()
            || Path::new("/sbin/iptables").exists()
            || Path::new("/usr/sbin/iptables").exists()
    }

    fn ip_cmd() -> Command {
        let android_ip = Path::new("/system_a/system/bin/ip");
        if android_ip.exists() {
            let mut c = Command::new(android_ip);
            c.env(
                "LD_LIBRARY_PATH",
                "/system_a/system/lib64:/system_a/system/lib64/bootstrap",
            );
            c
        } else {
            Command::new("ip")
        }
    }

    fn iptables_cmd() -> Command {
        let android_ipt = Path::new("/system_a/system/bin/iptables");
        if android_ipt.exists() {
            let mut c = Command::new(android_ipt);
            c.env(
                "LD_LIBRARY_PATH",
                "/system_a/system/lib64:/system_a/system/lib64/bootstrap",
            );
            c
        } else {
            Command::new("iptables")
        }
    }

    fn udhcpd_pid_file(cfg: &ContainerConfig) -> PathBuf {
        cfg.run_dir.join("udhcpd.pid")
    }

    fn stop_host_dhcpd(cfg: &ContainerConfig) {
        if let Ok(raw) = fs::read_to_string(udhcpd_pid_file(cfg)) {
            if let Ok(pid) = raw.trim().parse::<i32>() {
                if pid > 1 {
                    unsafe {
                        libc::kill(pid, libc::SIGTERM);
                    }
                }
            }
            let _ = fs::remove_file(udhcpd_pid_file(cfg));
        }
    }

    fn start_host_dhcpd(cfg: &ContainerConfig) -> bool {
        stop_host_dhcpd(cfg);
        let (prog, extra_arg): (&str, Option<&str>) = if Path::new("/bin/udhcpd").exists() {
            ("/bin/udhcpd", None)
        } else if Path::new("/usr/sbin/udhcpd").exists() {
            ("/usr/sbin/udhcpd", None)
        } else if Path::new("/bin/busybox").exists() {
            ("/bin/busybox", Some("udhcpd"))
        } else {
            return false;
        };
        let conf_path = cfg.run_dir.join("udhcpd.conf");
        let lease_path = cfg.run_dir.join("udhcpd.leases");
        let pid_path = udhcpd_pid_file(cfg);
        let _ = fs::write(&lease_path, b"");
        let host_resolv = fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
        let dns_list = super::resolve_container_dns_servers(&host_resolv).join(" ");
        let conf = format!(
            "start {guest}\n\
             end {guest_end}\n\
             interface {iface}\n\
             pidfile {pid}\n\
             lease_file {lease}\n\
             option subnet 255.255.255.0\n\
             option router {host}\n\
             option dns {dns_list}\n\
             option mtu {mtu}\n\
             option lease 86400\n",
            guest = GUEST_IP,
            guest_end = GUEST_DHCP_END_IP,
            iface = HOST_VETH,
            pid = pid_path.display(),
            lease = lease_path.display(),
            host = HOST_IP,
            mtu = CONTAINER_MTU,
        );
        if fs::write(&conf_path, conf).is_ok() {
            let mut cmd = Command::new(prog);
            if let Some(sub) = extra_arg {
                cmd.arg(sub);
            }
            return cmd
                .arg(&conf_path)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
        }
        false
    }

    /// Idempotently ensure host `baize-an0` IP/MTU, IPv4 forwarding, loose rp_filter,
    /// `iptables` OR pure-Rust `nf_tables` FORWARD + MASQUERADE (+ TCPMSS on iptables),
    /// and `udhcpd` are active. Called on BOTH `start` and `thaw` so switching Wi-Fi <-> 4G
    /// or recovering from host network changes never leaves Android offline.
    fn ensure_host_nat_ready(cfg: &ContainerConfig) -> bool {
        if !Path::new(&format!("/sys/class/net/{HOST_VETH}")).exists() {
            return false;
        }
        if crate::netlink::replace_ipv4_addr(HOST_VETH, [192, 168, 240, 1], 24).is_err() {
            let _ = ip_cmd()
                .args(["addr", "replace", HOST_IP_CIDR, "dev", HOST_VETH])
                .status();
        }
        if crate::netlink::set_link_up_and_mtu(HOST_VETH, Some(1400)).is_err() {
            let _ = ip_cmd()
                .args(["link", "set", HOST_VETH, "mtu", CONTAINER_MTU, "up"])
                .status();
        }
        let _ = fs::write("/proc/sys/net/ipv4/ip_forward", "1\n");
        for rp in [
            "/proc/sys/net/ipv4/conf/all/rp_filter",
            "/proc/sys/net/ipv4/conf/default/rp_filter",
            &format!("/proc/sys/net/ipv4/conf/{HOST_VETH}/rp_filter"),
        ] {
            let _ = fs::write(rp, "0\n");
        }
        if has_iptables_bin() {
            // Allow container outbound traffic (`-i baize-an0`) and ONLY stateful return traffic
            // (`-o baize-an0 -m conntrack --ctstate ESTABLISHED,RELATED`); never flip global FORWARD policy!
            let _ = iptables_cmd()
                .args(["-C", "FORWARD", "-i", HOST_VETH, "-j", "ACCEPT"])
                .status()
                .map(|st| {
                    if !st.success() {
                        let _ = iptables_cmd()
                            .args(["-I", "FORWARD", "1", "-i", HOST_VETH, "-j", "ACCEPT"])
                            .status();
                    }
                });
            let ct_ok = iptables_cmd()
                .args([
                    "-C",
                    "FORWARD",
                    "-o",
                    HOST_VETH,
                    "-m",
                    "conntrack",
                    "--ctstate",
                    "ESTABLISHED,RELATED",
                    "-j",
                    "ACCEPT",
                ])
                .status()
                .is_ok_and(|st| st.success())
                || iptables_cmd()
                    .args([
                        "-I",
                        "FORWARD",
                        "1",
                        "-o",
                        HOST_VETH,
                        "-m",
                        "conntrack",
                        "--ctstate",
                        "ESTABLISHED,RELATED",
                        "-j",
                        "ACCEPT",
                    ])
                    .status()
                    .is_ok_and(|st| st.success());
            if !ct_ok {
                let _ = iptables_cmd()
                    .args([
                        "-C",
                        "FORWARD",
                        "-o",
                        HOST_VETH,
                        "-m",
                        "state",
                        "--state",
                        "ESTABLISHED,RELATED",
                        "-j",
                        "ACCEPT",
                    ])
                    .status()
                    .map(|st| {
                        if !st.success() {
                            let _ = iptables_cmd()
                                .args([
                                    "-I",
                                    "FORWARD",
                                    "1",
                                    "-o",
                                    HOST_VETH,
                                    "-m",
                                    "state",
                                    "--state",
                                    "ESTABLISHED,RELATED",
                                    "-j",
                                    "ACCEPT",
                                ])
                                .status();
                        }
                    });
            }
            let _ = iptables_cmd()
                .args([
                    "-t",
                    "nat",
                    "-C",
                    "POSTROUTING",
                    "-s",
                    "192.168.240.0/24",
                    "!",
                    "-o",
                    HOST_VETH,
                    "-j",
                    "MASQUERADE",
                ])
                .status()
                .map(|st| {
                    if !st.success() {
                        let _ = iptables_cmd()
                            .args([
                                "-t",
                                "nat",
                                "-A",
                                "POSTROUTING",
                                "-s",
                                "192.168.240.0/24",
                                "!",
                                "-o",
                                HOST_VETH,
                                "-j",
                                "MASQUERADE",
                            ])
                            .status();
                    }
                });
            let _ = iptables_cmd()
                .args([
                    "-t",
                    "mangle",
                    "-C",
                    "FORWARD",
                    "-p",
                    "tcp",
                    "--tcp-flags",
                    "SYN,RST",
                    "SYN",
                    "-j",
                    "TCPMSS",
                    "--clamp-mss-to-pmtu",
                ])
                .status()
                .map(|st| {
                    if !st.success() {
                        let _ = iptables_cmd()
                            .args([
                                "-t",
                                "mangle",
                                "-I",
                                "FORWARD",
                                "1",
                                "-p",
                                "tcp",
                                "--tcp-flags",
                                "SYN,RST",
                                "SYN",
                                "-j",
                                "TCPMSS",
                                "--clamp-mss-to-pmtu",
                            ])
                            .status();
                    }
                });
        } else {
            // Pure-Rust NETLINK_NETFILTER nf_tables path (postmarketOS/Nura/Debian/Arch)
            let _ = crate::netlink::setup_nftables_nat(
                HOST_VETH,
                [192, 168, 240, 0],
                [255, 255, 255, 0],
            );
        }
        let dhcp_alive = fs::read_to_string(udhcpd_pid_file(cfg))
            .ok()
            .and_then(|s| s.trim().parse::<i32>().ok())
            .is_some_and(|p| p > 1 && Path::new(&format!("/proc/{p}/stat")).is_file());
        if dhcp_alive {
            true
        } else {
            start_host_dhcpd(cfg)
        }
    }

    pub(crate) fn teardown_iptables_nat() {
        if !has_iptables_bin() {
            return;
        }
        for args in [
            &["-D", "FORWARD", "-i", HOST_VETH, "-j", "ACCEPT"][..],
            &[
                "-D",
                "FORWARD",
                "-o",
                HOST_VETH,
                "-m",
                "conntrack",
                "--ctstate",
                "ESTABLISHED,RELATED",
                "-j",
                "ACCEPT",
            ][..],
            &[
                "-D",
                "FORWARD",
                "-o",
                HOST_VETH,
                "-m",
                "state",
                "--state",
                "ESTABLISHED,RELATED",
                "-j",
                "ACCEPT",
            ][..],
            &["-D", "FORWARD", "-o", HOST_VETH, "-j", "ACCEPT"][..],
            &[
                "-t",
                "nat",
                "-D",
                "POSTROUTING",
                "-s",
                "192.168.240.0/24",
                "!",
                "-o",
                HOST_VETH,
                "-j",
                "MASQUERADE",
            ][..],
            &[
                "-t",
                "mangle",
                "-D",
                "FORWARD",
                "-p",
                "tcp",
                "--tcp-flags",
                "SYN,RST",
                "SYN",
                "-j",
                "TCPMSS",
                "--clamp-mss-to-pmtu",
            ][..],
        ] {
            let _ = iptables_cmd().args(args).status();
        }
    }

    fn setup_host_veth(cfg: &ContainerConfig, child_pid: i32) -> bool {
        // Use a dedicated temporary peer name (`baize-an0p`) in the host namespace so we never
        // collide with a host `eth0`, then atomically move + rename to `eth0` inside container netns.
        const PEER_TMP: &str = "baize-an0p";
        let _ = crate::netlink::delete_link(HOST_VETH);
        let _ = crate::netlink::delete_link(PEER_TMP);
        let created = if crate::netlink::create_veth_pair(HOST_VETH, PEER_TMP).is_ok() {
            crate::netlink::move_link_to_netns_as(PEER_TMP, child_pid, GUEST_VETH).is_ok()
        } else {
            let _ = ip_cmd().args(["link", "del", HOST_VETH]).status();
            let pid_s = child_pid.to_string();
            ip_cmd()
                .args([
                    "link", "add", HOST_VETH, "type", "veth", "peer", "name", PEER_TMP,
                ])
                .status()
                .is_ok_and(|s| s.success())
                && ip_cmd()
                    .args(["link", "set", PEER_TMP, "netns", &pid_s, "name", GUEST_VETH])
                    .status()
                    .is_ok_and(|s| s.success())
        };
        if created {
            return ensure_host_nat_ready(cfg);
        }
        false
    }

    fn add_to_cgroup(cfg: &ContainerConfig, pid: i32) {
        ensure_freezer_cgroup_mounted(cfg);
        let v2 = cgroup_v2_dir(cfg);
        if v2.join("cgroup.procs").exists() {
            let _ = fs::write(v2.join("cgroup.procs"), format!("{pid}\n"));
        }
        let v1 = cgroup_v1_freezer_dir(cfg);
        if v1.join("cgroup.procs").exists() {
            let _ = fs::write(v1.join("cgroup.procs"), format!("{pid}\n"));
        }
    }

    fn is_frozen(cfg: &ContainerConfig) -> bool {
        if let Ok(s) = fs::read_to_string(cgroup_v2_dir(cfg).join("cgroup.freeze")) {
            if s.trim() == "1" {
                return true;
            }
        }
        if let Ok(s) = fs::read_to_string(cgroup_v1_freezer_dir(cfg).join("freezer.state")) {
            if s.trim().eq_ignore_ascii_case("FROZEN") || s.trim().eq_ignore_ascii_case("FREEZING") {
                return true;
            }
        }
        false
    }

    /// Sum proportional set size (`Pss:` from `/proc/<pid>/smaps_rollup`) across all processes
    /// in the container's PID namespace so Android zygote-shared pages are never double-counted.
    fn sum_container_pidns_rss_bytes(init_pid: i32) -> Option<u64> {
        let target_ns = fs::read_link(format!("/proc/{init_pid}/ns/pid")).ok()?;
        let mut total_kib = 0u64;
        for ent in fs::read_dir("/proc").ok()?.flatten() {
            let name = ent.file_name();
            let Some(s) = name.to_str() else { continue };
            if !s.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let p = ent.path();
            if fs::read_link(p.join("ns/pid")).ok().as_ref() != Some(&target_ns) {
                continue;
            }
            let mut added = false;
            if let Ok(rollup) = fs::read_to_string(p.join("smaps_rollup")) {
                for line in rollup.lines() {
                    if let Some(rest) = line.strip_prefix("Pss:") {
                        if let Some(kb) = rest
                            .split_whitespace()
                            .next()
                            .and_then(|v| v.parse::<u64>().ok())
                        {
                            total_kib = total_kib.saturating_add(kb);
                            added = true;
                        }
                        break;
                    }
                }
            }
            if !added && let Ok(status_txt) = fs::read_to_string(p.join("status")) {
                for line in status_txt.lines() {
                    if let Some(rest) = line.strip_prefix("RssAnon:") {
                        if let Some(kb) = rest
                            .split_whitespace()
                            .next()
                            .and_then(|v| v.parse::<u64>().ok())
                        {
                            total_kib = total_kib.saturating_add(kb);
                        }
                        break;
                    }
                }
            }
        }
        (total_kib > 0).then_some(total_kib * 1024)
    }

    pub fn status(cfg: &ContainerConfig) -> ContainerStatus {
        let pid = read_alive_pid(cfg);
        let frozen = is_frozen(cfg);
        let memory_bytes = fs::read_to_string(cgroup_v2_dir(cfg).join("memory.current"))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .or_else(|| pid.and_then(sum_container_pidns_rss_bytes));
        let state = match (pid, frozen) {
            (Some(_), true) => "frozen",
            (Some(_), false) => "running",
            (None, _) => "stopped",
        };
        let runtime = read_baize_runtime_meta(&cfg.state_dir.join("runtime/vendor_ro"));
        ContainerStatus {
            state: state.to_string(),
            init_pid: pid,
            adb_endpoint: format!("{GUEST_IP}:{}", cfg.adb_port),
            memory_bytes,
            data_dir: cfg.data_dir.to_string_lossy().to_string(),
            runtime,
        }
    }

    const BAIZE_ION_ASHMEM_SO: &[u8] = include_bytes!("../shim/libbaize_ion_ashmem.so");
    const BAIZE_CAPSULE_APK: &[u8] = include_bytes!("../assets/baize-capsule.apk");

    /// Remove any prior M3 GPU binary overlays from `ven_upper` BEFORE mounting overlayfs
    /// so switching between Adreno KGSL Turnip and SwiftShader (`pastel`) is 100% deterministic.
    fn clean_gpu_overlay_upper(ven_up: &Path) {
        for rel in [
            "lib64/hw/gralloc.default.so",
            "lib64/hw/vulkan.turnip.so",
            "lib64/hw/hwcomposer.waydroid.so",
            "lib64/libbaize_ion_ashmem.so",
            "etc/init/android.hardware.graphics.allocator@2.0-service.rc",
            "etc/init/baize_gpu.rc",
        ] {
            let _ = fs::remove_file(ven_up.join(rel));
        }
    }

    /// Stage the complete M3 Adreno KGSL Turnip hardware GPU stack into the container `/vendor` overlay:
    /// 1. Cached `vulkan.turnip.so` patched so `fallback_gralloc_get_buffer_info` returns `DRM_FORMAT_MOD_LINEAR`.
    /// 2. `gralloc.default.so` patched from 2x2 to 64x64 alignment (Adreno 620 `fdl6_layout` pitch).
    /// 3. Zero-libc `libbaize_ion_ashmem.so` LD_PRELOAD shim on `vendor.gralloc-2-0` allocating `/dev/ion` DMA-BUFs.
    /// Returns `true` if ALL pieces staged cleanly, or `false` to fall back gracefully to SwiftShader (`pastel`).
    fn setup_turnip_kgsl_gpu(cfg: &ContainerConfig, ven_ro: &Path, ven_mnt: &Path) -> bool {
        let Some(host_turnip) = detect_host_turnip_kgsl(cfg.hw_gpu) else {
            return false;
        };
        if !Path::new("/dev/ion").exists() {
            return false;
        }
        // 1. Prepare cached linear-AHB Turnip HAL
        let cache_dir = cfg.state_dir.join("cache");
        if fs::create_dir_all(&cache_dir).is_err() {
            return false;
        }
        let cached_turnip = cache_dir.join("vulkan.turnip.linear.so");
        let stamp_path = cache_dir.join("vulkan.turnip.linear.stamp");
        let src_meta = match fs::metadata(&host_turnip) {
            Ok(m) => m,
            Err(_) => return false,
        };
        let src_mtime = src_meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let stamp = format!("{}:{}:{src_mtime}\n", host_turnip.display(), src_meta.len());
        let cache_valid = cached_turnip.is_file()
            && fs::read_to_string(&stamp_path).ok().as_deref() == Some(stamp.as_str());
        if !cache_valid {
            let Ok(mut t_bytes) = fs::read(&host_turnip) else {
                return false;
            };
            if !patch_turnip_fallback_gralloc_linear(&mut t_bytes) {
                return false;
            }
            let tmp = cache_dir.join("vulkan.turnip.linear.so.tmp");
            if fs::write(&tmp, &t_bytes).is_err()
                || fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644)).is_err()
                || fs::rename(&tmp, &cached_turnip).is_err()
            {
                let _ = fs::remove_file(&tmp);
                return false;
            }
            let _ = fs::write(&stamp_path, &stamp);
        }

        // Commit host-provided linear Turnip Vulkan HAL (D14: host supplies GPU ICD so one
        // universal `vendor.img` runs across all ARM64 devices).
        let hw_dir = ven_mnt.join("lib64/hw");
        let init_dir = ven_mnt.join("etc/init");
        if fs::create_dir_all(&hw_dir).is_err() || fs::create_dir_all(&init_dir).is_err() {
            return false;
        }

        // Source-built Baize Minimal Android Runtime bakes native `/dev/ion` DMA-BUF allocation
        // and 64x64 alignment directly into `gralloc.default.so` (no binary patch or LD_PRELOAD!).
        let native_gralloc = read_baize_runtime_meta(ven_ro)
            .is_some_and(|m| m.native_gralloc_align64 && m.native_gralloc_ion);
        if !native_gralloc {
            // Legacy Waydroid fallback: binary-patch `gralloc.default.so` (64x64) + ION LD_PRELOAD shim
            let Ok(mut g_bytes) = fs::read(ven_ro.join("lib64/hw/gralloc.default.so")) else {
                return false;
            };
            if !patch_gralloc_default_align64(&mut g_bytes) {
                return false;
            }
            let alloc_rc_rel = "etc/init/android.hardware.graphics.allocator@2.0-service.rc";
            let Ok(orig_alloc_rc) = fs::read_to_string(ven_ro.join(alloc_rc_rel)) else {
                return false;
            };
            let patched_alloc_rc = inject_allocator_ion_preload_rc(&orig_alloc_rc);
            if !patched_alloc_rc.contains("libbaize_ion_ashmem.so") {
                return false;
            }
            let dst_shim = ven_mnt.join("lib64/libbaize_ion_ashmem.so");
            let dst_gralloc = hw_dir.join("gralloc.default.so");
            let dst_alloc_rc = ven_mnt.join(alloc_rc_rel);
            if fs::write(&dst_shim, BAIZE_ION_ASHMEM_SO).is_err()
                || fs::set_permissions(&dst_shim, fs::Permissions::from_mode(0o644)).is_err()
                || fs::write(&dst_gralloc, &g_bytes).is_err()
                || fs::set_permissions(&dst_gralloc, fs::Permissions::from_mode(0o644)).is_err()
                || fs::write(&dst_alloc_rc, &patched_alloc_rc).is_err()
                || fs::set_permissions(&dst_alloc_rc, fs::Permissions::from_mode(0o644)).is_err()
            {
                return false;
            }
        }

        let dst_turnip = hw_dir.join("vulkan.turnip.so");
        if !dst_turnip.exists() && File::create(&dst_turnip).is_err() {
            return false;
        }
        mount_call(
            Some(&cached_turnip.to_string_lossy()),
            &dst_turnip,
            None,
            libc::MS_BIND | libc::MS_RDONLY,
            None,
        )
        .is_ok()
    }

    pub fn start(cfg: &ContainerConfig) -> Result<ContainerStatus> {
        let res = start_inner(cfg);
        if res.is_err() {
            // Roll back any mounted overlays, loop devices, veth, or daemons on partial start failure.
            let _ = stop(cfg);
        }
        res
    }

    fn start_inner(cfg: &ContainerConfig) -> Result<ContainerStatus> {
        if let Some(pid) = read_alive_pid(cfg) {
            bail!("baize-android container already running (pid={pid})");
        }
        let pre = run_preflight(&cfg.state_dir, &cfg.data_dir);
        if !pre.ready {
            bail!(
                "kernel preflight failed — missing: {}",
                pre.missing.join("; ")
            );
        }

        let sys_img = cfg.state_dir.join("images/system.img");
        let ven_img = cfg.state_dir.join("images/vendor.img");
        validate_ext4_image(&sys_img)?;
        validate_ext4_image(&ven_img)?;

        fs::create_dir_all(&cfg.run_dir)?;
        fs::create_dir_all(&cfg.data_dir)?;

        let work = cfg.state_dir.join("runtime");
        let sys_ro = work.join("system_ro");
        let ven_ro = work.join("vendor_ro");
        let sys_up = work.join("overlay/sys_upper");
        let sys_wk = work.join("overlay/sys_work");
        let ven_up = work.join("overlay/ven_upper");
        let ven_wk = work.join("overlay/ven_work");
        let rootfs = work.join("rootfs");

        // Ensure clean slate from any prior crash or image upgrade: `/system` & `/vendor` are
        // immutable read-only partitions (all persistent Android state lives in `userdata.img`),
        // so resetting overlay upper/work dirs guarantees zero stale file shadowing across upgrades.
        let _ = stop(cfg);
        for d in [&sys_up, &sys_wk, &ven_up, &ven_wk] {
            let _ = fs::remove_dir_all(d);
        }

        for d in [&sys_ro, &ven_ro, &sys_up, &sys_wk, &ven_up, &ven_wk, &rootfs] {
            fs::create_dir_all(d)?;
        }

        let sys_loop = attach_loop_ro(&sys_img)?;
        let ven_loop = match attach_loop_ro(&ven_img) {
            Ok(v) => v,
            Err(e) => {
                detach_loop_dev(&sys_loop);
                return Err(e);
            }
        };
        let ud_img = userdata_img_path(cfg);
        ensure_userdata_ext4(&ud_img)?;
        let data_loop = match attach_loop_rw(&ud_img) {
            Ok(v) => v,
            Err(e) => {
                detach_loop_dev(&ven_loop);
                detach_loop_dev(&sys_loop);
                return Err(e);
            }
        };
        fs::write(loops_file(cfg), format!("{sys_loop}\n{ven_loop}\n{data_loop}\n"))?;

        mount_call(Some(&sys_loop), &sys_ro, Some("ext4"), libc::MS_RDONLY, None)?;
        mount_call(Some(&ven_loop), &ven_ro, Some("ext4"), libc::MS_RDONLY, None)?;

        let sys_ov_opts = format!(
            "lowerdir={},upperdir={},workdir={}",
            sys_ro.display(),
            sys_up.display(),
            sys_wk.display()
        );
        mount_call(Some("overlay"), &rootfs, Some("overlay"), 0, Some(&sys_ov_opts))?;

        let ven_mnt = rootfs.join("vendor");
        fs::create_dir_all(&ven_mnt)?;
        clean_gpu_overlay_upper(&ven_up);
        let ven_ov_opts = format!(
            "lowerdir={},upperdir={},workdir={}",
            ven_ro.display(),
            ven_up.display(),
            ven_wk.display()
        );
        mount_call(Some("overlay"), &ven_mnt, Some("overlay"), 0, Some(&ven_ov_opts))?;

        // Pure-64-bit runtime safeguard 1: strip 32-bit-only `android.hardware.media.omx` from
        // VINTF `manifest.xml` whenever `mediacodec` / `IOmxStore` binary is absent so `mediaserver`
        // never deadlocks `MediaCodec` and `MediaProvider` FUSE (`/storage/emulated/0`).
        let has_omx_bin = ven_ro.join("bin/hw/android.hardware.media.omx@1.0-service").exists()
            || sys_ro.join("system/bin/mediacodec").exists();
        if !has_omx_bin {
            let vintf_rel = "etc/vintf/manifest.xml";
            if let Ok(orig_vintf) = fs::read_to_string(ven_ro.join(vintf_rel)) {
                let cleaned = strip_missing_omx_from_vintf_manifest(&orig_vintf);
                if cleaned != orig_vintf {
                    let dst_vintf = ven_mnt.join(vintf_rel);
                    if let Some(p) = dst_vintf.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    let _ = fs::write(&dst_vintf, cleaned);
                    let _ = fs::set_permissions(&dst_vintf, fs::Permissions::from_mode(0o644));
                }
            }
        }

        // Pure-64-bit runtime safeguard 2: keep `ro.*build.fingerprint` & `ro.build.display.id`
        // strictly <= 91 bytes so legacy `__system_property_get()` calls in native app SDKs succeed.
        for (src_p, dst_p) in [
            (sys_ro.join("system/build.prop"), rootfs.join("system/build.prop")),
            (
                sys_ro.join("system/system_ext/etc/build.prop"),
                rootfs.join("system/system_ext/etc/build.prop"),
            ),
            (
                sys_ro.join("system/product/etc/build.prop"),
                rootfs.join("system/product/etc/build.prop"),
            ),
            (ven_ro.join("build.prop"), ven_mnt.join("build.prop")),
        ] {
            if let Ok(orig) = fs::read_to_string(&src_p) {
                let (clamped, changed) = clamp_long_build_props(&orig);
                if changed {
                    if let Some(p) = dst_p.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    let _ = fs::write(&dst_p, clamped);
                    let _ = fs::set_permissions(&dst_p, fs::Permissions::from_mode(0o644));
                }
            }
        }

        // Inject M3 Adreno KGSL Turnip Vulkan HAL + ION DMA-BUF shim + 64x64 gralloc alignment
        let hw_turnip_active = setup_turnip_kgsl_gpu(cfg, &ven_ro, &ven_mnt);

        // Inject Waydroid/Baize vendor overlay props into `/vendor/waydroid.prop`
        // (read directly by Waydroid's `/system/bin/init`) & sandbox init rc + M3 ALSA audio config
        let prop_path = ven_mnt.join("waydroid.prop");
        fs::write(&prop_path, generate_baize_props_with_hw_gpu(cfg, hw_turnip_active))?;
        let _ = fs::set_permissions(&prop_path, fs::Permissions::from_mode(0o644));
        let init_dir = ven_mnt.join("etc/init");
        fs::create_dir_all(&init_dir)?;
        let rc_path = init_dir.join("baize_sandbox.rc");
        fs::write(&rc_path, generate_baize_init_rc(cfg))?;
        let _ = fs::set_permissions(&rc_path, fs::Permissions::from_mode(0o644));
        let ven_bin_dir = ven_mnt.join("bin");
        fs::create_dir_all(&ven_bin_dir)?;
        let settings_path = ven_bin_dir.join("baize-android-settings.sh");
        fs::write(&settings_path, generate_baize_settings_script())?;
        let _ = fs::set_permissions(&settings_path, fs::Permissions::from_mode(0o755));
        let slim_path = ven_mnt.join("bin/baize-android-slim.sh");
        fs::write(&slim_path, generate_baize_slim_script())?;
        let _ = fs::set_permissions(&slim_path, fs::Permissions::from_mode(0o755));
        let cap_act_path = ven_mnt.join("bin/baize-android-capsule-activate.sh");
        fs::write(&cap_act_path, generate_baize_capsule_activate_script())?;
        let _ = fs::set_permissions(&cap_act_path, fs::Permissions::from_mode(0o755));
        let post_cap_path = ven_mnt.join("bin/baize-android-post-capsule.sh");
        fs::write(&post_cap_path, generate_baize_post_capsule_script())?;
        let _ = fs::set_permissions(&post_cap_path, fs::Permissions::from_mode(0o755));
        let cap_dir = ven_mnt.join("app/BaizeCapsule");
        fs::create_dir_all(&cap_dir)?;
        let cap_apk_path = cap_dir.join("BaizeCapsule.apk");
        fs::write(&cap_apk_path, BAIZE_CAPSULE_APK)?;
        let _ = fs::set_permissions(&cap_apk_path, fs::Permissions::from_mode(0o644));

        // Inject `/system/etc/asound.conf`, `/vendor/etc/asound.conf`, AND append to
        // `/vendor/usr/share/alsa/alsa.conf` only for legacy images without native audio FIFO bridge.
        let native_audio = read_baize_runtime_meta(&ven_ro).is_some_and(|m| m.native_audio_fifo);
        if !native_audio {
            let asound_conf = generate_baize_asound_conf();
            for asound_dst in [
                rootfs.join("system/etc/asound.conf"),
                ven_mnt.join("etc/asound.conf"),
            ] {
                if let Some(p) = asound_dst.parent() {
                    let _ = fs::create_dir_all(p);
                }
                let _ = fs::write(&asound_dst, asound_conf);
                let _ = fs::set_permissions(&asound_dst, fs::Permissions::from_mode(0o644));
            }
            let vendor_alsa_conf = ven_mnt.join("usr/share/alsa/alsa.conf");
            if let Ok(mut base) = fs::read_to_string(&vendor_alsa_conf) {
                if !base.contains("/run/xdg/audio.fifo") {
                    base.push('\n');
                    base.push_str(asound_conf);
                    let _ = fs::write(&vendor_alsa_conf, base);
                }
            }
        }

        // Persistent sparse ext4 `/home/android/userdata.img` mounted at `/data`
        // (preserves all Android multi-UID permissions across host reboots & strictly isolated from host `/home`)
        let data_mnt = rootfs.join("data");
        fs::create_dir_all(&data_mnt)?;
        mount_call(Some(&data_loop), &data_mnt, Some("ext4"), 0, None)?;

        // Pre-populate host-only `/run/baize-android/capsule.uid` from persistent `packages.list`
        // so `aginx-channels` and `aginx-term` can authenticate `com.baize.capsule` via `SO_PEERCRED`
        // immediately from cold-boot t=0.
        if let Ok(raw) = fs::read_to_string(data_mnt.join("system/packages.list")) {
            if let Some(uid) = parse_capsule_uid_from_packages_list(&raw) {
                let uid_file = cfg.run_dir.join("capsule.uid");
                let _ = fs::write(&uid_file, format!("{uid}\n"));
                let _ = fs::set_permissions(&uid_file, fs::Permissions::from_mode(0o644));
            }
        }

        // Start embedded pure-Rust headless Wayland compositor so Waydroid's hwcomposer@2.1 connects cleanly
        spawn_wayland_bridge(cfg)?;

        // Prepare standard mountpoints & minimal safe device bind-mounts inside a clean tmpfs `/dev`
        for sub in ["proc", "sys", "dev", "mnt", "storage", "cache", "tmp", "run", "run/xdg", "run/user/1000", ".old_root"] {
            let _ = fs::create_dir_all(rootfs.join(sub));
        }
        let host_xdg = cfg.run_dir.join("xdg");
        for mnt_rel in ["run/xdg", "run/user/1000"] {
            mount_call(
                Some(&host_xdg.to_string_lossy()),
                &rootfs.join(mnt_rel),
                None,
                libc::MS_BIND,
                None,
            )?;
        }
        mount_call(
            Some("tmpfs"),
            &rootfs.join("dev"),
            Some("tmpfs"),
            libc::MS_NOSUID,
            Some("mode=0755,size=16m"),
        )?;
        for sub in ["dev/pts", "dev/shm", "dev/dri", "dev/binderfs", "dev/input"] {
            let _ = fs::create_dir_all(rootfs.join(sub));
        }
        // Bind-mount our pre-opened O_RDWR `wl_touch_events` FIFO into container `/dev/input/`
        // so hwcomposer.waydroid.so writes touch events to InputFlinger while Android `init`'s
        // keychord scanner NEVER blocks in `fifo_open`!
        let host_fifo = touch_fifo_host_path(cfg);
        if host_fifo.exists() {
            let dst_fifo = rootfs.join("dev/input/wl_touch_events");
            if !dst_fifo.exists() {
                let _ = File::create(&dst_fifo);
            }
            let _ = mount_call(
                Some(&host_fifo.to_string_lossy()),
                &dst_fifo,
                None,
                libc::MS_BIND,
                None,
            );
        }
        // Create container-owned 0666 char nodes for null/zero/full (never inherit host 0660
        // mdev permissions, which would make non-root Android services abort opening /dev/null!).
        // Note: do NOT pre-create `/dev/socket`, `/dev/kmsg`, `/dev/random`, or `/dev/urandom` —
        // Android's `FirstStageMain` explicitly calls mkdir/mknod on those 4 and aborts on EEXIST.
        for (name, major, minor) in [("null", 1u32, 3u32), ("zero", 1, 5), ("full", 1, 7)] {
            let p = rootfs.join("dev").join(name);
            let _ = fs::remove_file(&p);
            if let Ok(cp) = cpath(&p) {
                unsafe {
                    let dev = libc::makedev(major, minor);
                    libc::mknod(cp.as_ptr(), libc::S_IFCHR | 0o666, dev);
                }
                let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o666));
            }
        }
        for (hdev, rdev, mode) in [
            ("/dev/ashmem", "ashmem", Some(0o666u32)),
            ("/dev/ion", "ion", Some(0o666u32)),
            ("/dev/dri/renderD128", "dri/renderD128", Some(0o666u32)),
            ("/dev/kgsl-3d0", "kgsl-3d0", Some(0o666u32)),
        ] {
            bind_device_node(hdev, &rootfs, rdev);
            if let Some(m) = mode {
                let p = rootfs.join("dev").join(rdev);
                if p.exists() {
                    let _ = fs::set_permissions(&p, fs::Permissions::from_mode(m));
                }
            }
        }

        let static_binder_rdevs = probe_static_binder_rdevs();

        // Sync pipe so parent configures netns & cgroup before child execs Android `/system/bin/init`
        let mut pipe_fds = [0i32; 2];
        if unsafe { libc::pipe(pipe_fds.as_mut_ptr()) } != 0 {
            bail!("pipe() failed: {}", std::io::Error::last_os_error());
        }

        let mut clone_flags: libc::c_long = (libc::CLONE_NEWPID
            | libc::CLONE_NEWNS
            | libc::CLONE_NEWUTS
            | libc::CLONE_NEWIPC
            | libc::SIGCHLD) as libc::c_long;
        if cfg.enable_network {
            clone_flags |= libc::CLONE_NEWNET as libc::c_long;
        }
        let flags = clone_flags;

        let pid = unsafe { libc::syscall(libc::SYS_clone, flags, 0usize, 0usize, 0usize, 0usize) } as i32;
        if pid < 0 {
            unsafe {
                libc::close(pipe_fds[0]);
                libc::close(pipe_fds[1]);
            }
            bail!("clone(NEWPID|NEWNS|NEWUTS|NEWIPC|NEWNET) failed: {}", std::io::Error::last_os_error());
        }

        if pid == 0 {
            // === CONTAINER PID 1 CHILD ===
            unsafe { libc::close(pipe_fds[1]) };
            let mut go = [0u8; 1];
            let mut r = unsafe { <File as std::os::unix::io::FromRawFd>::from_raw_fd(pipe_fds[0]) };
            let _ = r.read_exact(&mut go);
            drop(r);
            let dhcp_active = go[0] == 2;

            let log_path = cfg.run_dir.join("init.log");
            let log_fd = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&log_path)
                .ok();

            // Detach from caller's tty/pipes and close ALL inherited host FDs >= 3
            // (e.g. host init/adbd may leak /dev/sda19 on FD 3, which causes Android zygote64
            // to abort with "Unsupported st_mode for FD 3: BLOCK").
            unsafe {
                libc::setsid();
                if let Ok(dn) = OpenOptions::new().read(true).write(true).open("/dev/null") {
                    libc::dup2(dn.as_raw_fd(), 0);
                }
                if let Some(ref lf) = log_fd {
                    libc::dup2(lf.as_raw_fd(), 1);
                    libc::dup2(lf.as_raw_fd(), 2);
                }
                drop(log_fd);
                for fd in 3..1024 {
                    libc::close(fd);
                }
            }

            if let Err(err) = child_enter_and_exec(
                &rootfs,
                cfg.enable_network,
                dhcp_active,
                static_binder_rdevs.as_ref(),
            ) {
                eprintln!("aginx-android child PID 1 fatal: {err:#}");
            }
            unsafe { libc::_exit(127) };
        }

        // === HOST PARENT ===
        unsafe { libc::close(pipe_fds[0]) };
        add_to_cgroup(cfg, pid);
        let dhcp_active = if cfg.enable_network {
            setup_host_veth(cfg, pid)
        } else {
            false
        };
        fs::write(pid_file(cfg), format!("{pid}\n"))?;
        let mut w = unsafe { <File as std::os::unix::io::FromRawFd>::from_raw_fd(pipe_fds[1]) };
        let _ = w.write_all(&[if dhcp_active { 2u8 } else { 1u8 }]);
        drop(w);

        std::thread::sleep(Duration::from_millis(400));
        let st = status(cfg);
        if st.state == "stopped" {
            let log = fs::read_to_string(cfg.run_dir.join("init.log")).unwrap_or_default();
            bail!("Android container init exited immediately: {}", log.trim());
        }
        Ok(st)
    }

    fn child_enter_and_exec(
        rootfs: &Path,
        enable_network: bool,
        dhcp_active: bool,
        static_binder_rdevs: Option<&[(String, libc::dev_t); 3]>,
    ) -> Result<()> {
        // Bring up container netns interfaces via pure-Rust NETLINK_ROUTE (zero `/sbin/ip` dep).
        // When host `udhcpd` is running, bring `eth0` UP with MTU 1400 WITHOUT pre-binding
        // `192.168.240.2` so Android `DhcpClient` leases cleanly into `netd` & `ConnectivityService`
        // with zero ARP conflict! Only fall back to static IP if host has no `udhcpd`.
        if enable_network {
            if crate::netlink::set_link_up_and_mtu("lo", None).is_err() {
                let _ = ip_cmd().args(["link", "set", "lo", "up"]).status();
            }
            if crate::netlink::set_link_up_and_mtu(GUEST_VETH, Some(1400)).is_err() {
                let _ = ip_cmd()
                    .args(["link", "set", GUEST_VETH, "mtu", CONTAINER_MTU, "up"])
                    .status();
            }
            if !dhcp_active {
                if crate::netlink::replace_ipv4_addr(GUEST_VETH, [192, 168, 240, 2], 24).is_err() {
                    let _ = ip_cmd()
                        .args(["addr", "add", GUEST_IP_CIDR, "dev", GUEST_VETH])
                        .status();
                }
                if crate::netlink::add_default_ipv4_route([192, 168, 240, 1]).is_err() {
                    let _ = ip_cmd()
                        .args(["route", "add", "default", "via", HOST_IP])
                        .status();
                }
            }
        }

        // Isolate mount propagation before switching root. Note: when invoked inside a chroot
        // (`pmos-ride` `/baize`), `/` is not a mountpoint so MS_PRIVATE on `/` returns EINVAL;
        // applying MS_PRIVATE directly on `rootfs` (an overlay mountpoint) always succeeds.
        let _ = mount_call(
            None,
            Path::new("/"),
            None,
            libc::MS_REC | libc::MS_PRIVATE,
            None,
        );
        let _ = mount_call(None, rootfs, None, libc::MS_REC | libc::MS_PRIVATE, None);
        std::env::set_current_dir(rootfs)?;
        let dot = cstr(".")?;
        let old = cstr(".old_root")?;
        let rc = unsafe { libc::syscall(libc::SYS_pivot_root, dot.as_ptr(), old.as_ptr()) };
        if rc == 0 {
            std::env::set_current_dir("/")?;
            umount_lazy(Path::new("/.old_root"));
            let _ = fs::remove_dir("/.old_root");
        } else {
            // `pmos-ride` chroot fallback: current root `/baize` is not a mountpoint -> chroot(".")
            let c_rc = unsafe { libc::chroot(dot.as_ptr()) };
            if c_rc != 0 {
                bail!(
                    "pivot_root and chroot fallback both failed: {}",
                    std::io::Error::last_os_error()
                );
            }
            std::env::set_current_dir("/")?;
            let _ = fs::remove_dir("/.old_root");
        }

        // Fresh container virtual filesystems
        mount_call(Some("proc"), Path::new("/proc"), Some("proc"), 0, None)?;
        mount_call(Some("sysfs"), Path::new("/sys"), Some("sysfs"), 0, None)?;
        mount_call(Some("devpts"), Path::new("/dev/pts"), Some("devpts"), 0, Some("newinstance,ptmxmode=0666"))?;
        let _ = fs::remove_file("/dev/ptmx");
        let _ = std::os::unix::fs::symlink("pts/ptmx", "/dev/ptmx");
        mount_call(Some("tmpfs"), Path::new("/dev/shm"), Some("tmpfs"), 0, Some("mode=1777"))?;
        mount_call(Some("tmpfs"), Path::new("/tmp"), Some("tmpfs"), 0, Some("mode=1777"))?;
        setup_binderfs_in_container(static_binder_rdevs)?;

        let hostname = b"baize-android";
        unsafe {
            libc::sethostname(hostname.as_ptr() as *const libc::c_char, hostname.len());
        }

        // Locate Android init binary (`/init` or `/system/bin/init`)
        let init_bin = if Path::new("/init").exists() {
            "/init"
        } else {
            "/system/bin/init"
        };
        let c_init = cstr(init_bin)?;
        let argv = [c_init.as_ptr(), std::ptr::null()];
        let env_strs = [
            cstr("PATH=/product/bin:/apex/com.android.runtime/bin:/system/bin:/system/xbin:/vendor/bin")?,
            cstr("ANDROID_ROOT=/system")?,
            cstr("ANDROID_DATA=/data")?,
            cstr("ANDROID_STORAGE=/storage")?,
            cstr("XDG_RUNTIME_DIR=/run/xdg")?,
            cstr("WAYLAND_DISPLAY=wayland-0")?,
        ];
        let mut envp: Vec<*const libc::c_char> = env_strs.iter().map(|s| s.as_ptr()).collect();
        envp.push(std::ptr::null());

        // Redirect stdout/stderr to container `/dev/null` and close all FDs >= 3 before execve
        // so Android init/zygote never inherits any host/old-root file descriptors.
        if let Ok(dn) = OpenOptions::new().read(true).write(true).open("/dev/null") {
            let dfd = dn.as_raw_fd();
            unsafe {
                libc::dup2(dfd, 0);
                libc::dup2(dfd, 1);
                libc::dup2(dfd, 2);
            }
            drop(dn);
        }
        for fd in 3..1024 {
            unsafe {
                libc::close(fd);
            }
        }

        // Drop CAP_SYS_BOOT / CAP_SYS_MODULE / CAP_SYS_RAWIO / CAP_SYS_TIME BEFORE execve
        // so Android init's critical-service reboot("bootloader") can NEVER reboot/poweroff host!
        drop_host_dangerous_caps();

        unsafe {
            libc::execve(c_init.as_ptr(), argv.as_ptr(), envp.as_ptr());
        }
        Err(anyhow!(
            "execve({init_bin}) failed: {}",
            std::io::Error::last_os_error()
        ))
    }

    pub fn freeze(cfg: &ContainerConfig, do_freeze: bool) -> Result<ContainerStatus> {
        if read_alive_pid(cfg).is_none() {
            bail!("baize-android container is not running");
        }
        if !do_freeze && cfg.enable_network {
            // Re-verify host NAT / baize-an0 IP / udhcpd / TCPMSS on thaw so switching
            // Wi-Fi <-> 4G while frozen never leaves Android offline.
            let _ = ensure_host_nat_ready(cfg);
        }
        ensure_freezer_cgroup_mounted(cfg);
        let v2_path = cgroup_v2_dir(cfg).join("cgroup.freeze");
        if v2_path.exists() {
            fs::write(&v2_path, if do_freeze { "1\n" } else { "0\n" })
                .with_context(|| format!("write {}", v2_path.display()))?;
            return Ok(status(cfg));
        }
        let v1_path = cgroup_v1_freezer_dir(cfg).join("freezer.state");
        if v1_path.exists() {
            fs::write(&v1_path, if do_freeze { "FROZEN\n" } else { "THAWED\n" })
                .with_context(|| format!("write {}", v1_path.display()))?;
            return Ok(status(cfg));
        }
        bail!("neither cgroup v2 freezer nor cgroup v1 freezer is available");
    }

    pub fn stop(cfg: &ContainerConfig) -> Result<ContainerStatus> {
        // Thaw first so SIGTERM/SIGKILL is delivered immediately
        let _ = fs::write(cgroup_v2_dir(cfg).join("cgroup.freeze"), "0\n");
        let _ = fs::write(cgroup_v1_freezer_dir(cfg).join("freezer.state"), "THAWED\n");
        if let Some(pid) = read_alive_pid(cfg) {
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
            for _ in 0..20 {
                if read_alive_pid(cfg).is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            if read_alive_pid(cfg).is_some() {
                unsafe {
                    libc::kill(pid, libc::SIGKILL);
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        }
        let _ = fs::remove_file(pid_file(cfg));
        stop_host_dhcpd(cfg);
        stop_wayland_bridge(cfg);
        if crate::netlink::delete_link(HOST_VETH).is_err() {
            let _ = ip_cmd().args(["link", "del", HOST_VETH]).status();
        }
        if has_iptables_bin() {
            teardown_iptables_nat();
        } else {
            crate::netlink::teardown_nftables_nat();
        }

        let work = cfg.state_dir.join("runtime");
        let rootfs = work.join("rootfs");
        umount_lazy(&rootfs.join("vendor/lib64/hw/vulkan.turnip.so"));
        umount_lazy(&rootfs.join("dev/input/wl_touch_events"));
        umount_lazy(&rootfs.join("run/user/1000"));
        umount_lazy(&rootfs.join("run/xdg"));
        umount_lazy(&rootfs.join("dev"));
        umount_lazy(&rootfs.join("data"));
        umount_lazy(&rootfs.join("vendor"));
        umount_lazy(&rootfs);
        umount_lazy(&work.join("vendor_ro"));
        umount_lazy(&work.join("system_ro"));
        umount_lazy(&cgroup_v2_root(cfg));
        umount_lazy(&cgroup_v1_freezer_root(cfg));
        detach_loops(cfg);
        Ok(status(cfg))
    }

    /// Collect container Android environment (`BOOTCLASSPATH`, `ANDROID_ART_ROOT`, `PATH`, etc.)
    /// from `/init.environ.rc` AND Android 13's `/data/system/environ/classpath` (which is `0600
    /// system:system`, so this MUST be called as root BEFORE dropping to uid=2000).
    fn collect_android_env() -> Vec<CString> {
        let mut pairs: Vec<(String, String)> = vec![
            (
                "PATH".into(),
                "/product/bin:/apex/com.android.runtime/bin:/system/bin:/system/xbin:/vendor/bin"
                    .into(),
            ),
            ("ANDROID_ROOT".into(), "/system".into()),
            ("ANDROID_DATA".into(), "/data".into()),
            ("ANDROID_STORAGE".into(), "/storage".into()),
            ("EXTERNAL_STORAGE".into(), "/sdcard".into()),
        ];
        for path in ["/init.environ.rc", "/data/system/environ/classpath"] {
            if let Ok(raw) = fs::read_to_string(path) {
                merge_android_environ_lines(&mut pairs, &raw);
            }
        }
        pairs
            .into_iter()
            .filter_map(|(k, v)| CString::new(format!("{k}={v}")).ok())
            .collect()
    }

    fn exec_in_container_inner(
        cfg: &ContainerConfig,
        cmd: &[String],
        capture_stdout: bool,
        as_shell_uid: bool,
    ) -> Result<(i32, String)> {
        let pid = read_alive_pid(cfg).ok_or_else(|| anyhow!("baize-android is not running"))?;
        if cmd.is_empty() {
            bail!("exec requires a command (e.g. /system/bin/getprop sys.boot_completed)");
        }
        let mut out_pipe = [-1i32; 2];
        if capture_stdout && unsafe { libc::pipe(out_pipe.as_mut_ptr()) } != 0 {
            bail!("pipe failed: {}", std::io::Error::last_os_error());
        }

        // Fork an outer helper BEFORE `setns` so the caller stays in host namespaces and can
        // invoke `exec_in_container` / `exec_capture_in_container` repeatedly in one process.
        let outer = unsafe { libc::fork() };
        if outer < 0 {
            if capture_stdout {
                unsafe {
                    libc::close(out_pipe[0]);
                    libc::close(out_pipe[1]);
                }
            }
            bail!("fork before setns failed: {}", std::io::Error::last_os_error());
        }
        if outer == 0 {
            if capture_stdout {
                unsafe {
                    libc::close(out_pipe[0]);
                    libc::dup2(out_pipe[1], 1);
                    libc::close(out_pipe[1]);
                }
            }
            // Open `/proc/{pid}/root` BEFORE `setns` so chroot-rooted containers (`pmos-ride`)
            // also land cleanly inside the container rootfs after `setns(mnt)`.
            let root_c = cstr(&format!("/proc/{pid}/root")).unwrap();
            let root_fd = unsafe {
                libc::open(
                    root_c.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
                )
            };

            let mut ns_files = Vec::new();
            for ns in ["uts", "ipc", "net", "pid", "mnt"] {
                let p = format!("/proc/{pid}/ns/{ns}");
                let Ok(f) = File::open(&p) else {
                    unsafe { libc::_exit(125) };
                };
                ns_files.push(f);
            }
            for f in &ns_files {
                if unsafe { libc::setns(f.as_raw_fd(), 0) } != 0 {
                    unsafe { libc::_exit(125) };
                }
            }
            drop(ns_files);

            let inner = unsafe { libc::fork() };
            if inner < 0 {
                unsafe { libc::_exit(125) };
            }
            if inner == 0 {
                // Fail-closed: MUST enter container rootfs before executing anything.
                if root_fd < 0 {
                    unsafe { libc::_exit(125) };
                }
                unsafe {
                    let dot = b".\0";
                    if libc::fchdir(root_fd) != 0
                        || libc::chroot(dot.as_ptr() as *const libc::c_char) != 0
                    {
                        libc::close(root_fd);
                        libc::_exit(125);
                    }
                    libc::close(root_fd);
                }
                if std::env::set_current_dir("/").is_err() {
                    unsafe { libc::_exit(125) };
                }
                // Drop host-dangerous capabilities (CAP_SYS_BOOT/MODULE/RAWIO/TIME) inside exec'd tool.
                drop_host_dangerous_caps();
                // Collect container env as root BEFORE dropping to uid=2000 so Android 13's
                // `/data/system/environ/classpath` (0600 system:system) is readable and
                // `BOOTCLASSPATH` is populated for `uiautomator`, `app_process`, `monkey`.
                let env_strs = collect_android_env();
                if as_shell_uid {
                    // Android 13 `AppOpsService.checkPackage` maps uid=2000 -> `com.android.shell`
                    // (whereas uid=0 has no package and throws NPE in `settings put` / `am start`).
                    unsafe {
                        let groups: [libc::gid_t; 3] = [2000, 1007, 3003]; // shell, log, inet
                        if libc::setgroups(groups.len() as _, groups.as_ptr()) != 0
                            || libc::setgid(2000) != 0
                            || libc::setuid(2000) != 0
                        {
                            libc::_exit(125);
                        }
                    }
                }
                let mut c_args = Vec::with_capacity(cmd.len());
                for a in cmd {
                    match cstr(a) {
                        Ok(cs) => c_args.push(cs),
                        Err(_) => unsafe { libc::_exit(126) },
                    }
                }
                let mut ptrs: Vec<*const libc::c_char> =
                    c_args.iter().map(|s| s.as_ptr()).collect();
                ptrs.push(std::ptr::null());
                let mut envp: Vec<*const libc::c_char> =
                    env_strs.iter().map(|s| s.as_ptr()).collect();
                envp.push(std::ptr::null());
                unsafe {
                    libc::execve(c_args[0].as_ptr(), ptrs.as_ptr(), envp.as_ptr());
                    libc::_exit(127);
                }
            }
            let mut wstatus: libc::c_int = 0;
            unsafe {
                libc::waitpid(inner, &mut wstatus, 0);
            }
            let code = if libc::WIFEXITED(wstatus) {
                libc::WEXITSTATUS(wstatus)
            } else {
                1
            };
            unsafe { libc::_exit(code) };
        }

        let mut captured = String::new();
        if capture_stdout {
            unsafe { libc::close(out_pipe[1]) };
            let mut r =
                unsafe { <File as std::os::unix::io::FromRawFd>::from_raw_fd(out_pipe[0]) };
            let _ = r.read_to_string(&mut captured);
        }
        let mut wstatus: libc::c_int = 0;
        unsafe {
            libc::waitpid(outer, &mut wstatus, 0);
        }
        let code = if libc::WIFEXITED(wstatus) {
            libc::WEXITSTATUS(wstatus)
        } else {
            1
        };
        Ok((code, captured))
    }

    pub fn exec_in_container(cfg: &ContainerConfig, cmd: &[String]) -> Result<i32> {
        let (code, _) = exec_in_container_inner(cfg, cmd, false, false)?;
        Ok(code)
    }

    pub fn exec_in_container_as_shell(cfg: &ContainerConfig, cmd: &[String]) -> Result<i32> {
        let (code, _) = exec_in_container_inner(cfg, cmd, false, true)?;
        Ok(code)
    }

    pub fn exec_capture_in_container(cfg: &ContainerConfig, cmd: &[String]) -> Result<(i32, String)> {
        exec_in_container_inner(cfg, cmd, true, false)
    }

    pub fn exec_capture_as_shell(cfg: &ContainerConfig, cmd: &[String]) -> Result<(i32, String)> {
        exec_in_container_inner(cfg, cmd, true, true)
    }

    /// Live-install and activate `BaizeCapsule.apk` (`com.baize.capsule`: BaizeHomeActivity +
    /// BaizeNotifListener + BaizeImeService) inside a running container WITHOUT restarting the
    /// container or disturbing user apps like WeChat, then disable replaced/idle bloat packages.
    pub fn setup_capsule(cfg: &ContainerConfig) -> Result<CapsuleSetupReport> {
        if read_alive_pid(cfg).is_none() {
            bail!("baize-android container is not running");
        }
        if is_frozen(cfg) {
            let _ = freeze(cfg, false);
        }

        // 1. Stage embedded BaizeCapsule.apk into live container `/data/local/tmp/` and install.
        //    Use `sh -c "... 2>&1"` so Android `pm install` stderr (`INSTALL_FAILED_UPDATE_INCOMPATIBLE`)
        //    is captured cleanly for automatic reinstall recovery on signing-key changes.
        let mounted_tmp = cfg.state_dir.join("runtime/rootfs/data/local/tmp");
        let tmp_dir = if mounted_tmp.is_dir() {
            mounted_tmp
        } else {
            cfg.data_dir.join("local/tmp")
        };
        fs::create_dir_all(&tmp_dir)?;
        let fname = format!("baize-capsule-{}.apk", std::process::id());
        let host_apk = tmp_dir.join(&fname);
        fs::write(&host_apk, BAIZE_CAPSULE_APK)?;
        let _ = fs::set_permissions(&host_apk, fs::Permissions::from_mode(0o644));
        let container_apk = format!("/data/local/tmp/{fname}");

        let install_sh = format!("pm install -r -g '{container_apk}' 2>&1");
        let (rc, out) = exec_capture_in_container(
            cfg,
            &["/system/bin/sh".into(), "-c".into(), install_sh.clone()],
        )?;
        if rc != 0 || !out.contains("Success") {
            // Re-signing update fallback: uninstall ONLY com.baize.capsule as uid=2000 (shell;
            // Android 13 AppOpsService.checkPackage throws NPE on `pm uninstall` as uid=0!)
            if out.contains("INCOMPATIBLE") || out.contains("SIGNATURES") || out.contains("DOWNGRADE") {
                let _ = exec_capture_as_shell(
                    cfg,
                    &[
                        "/system/bin/pm".into(),
                        "uninstall".into(),
                        CAPSULE_PKG.into(),
                    ],
                );
                let (rc2, out2) = exec_capture_as_shell(
                    cfg,
                    &["/system/bin/sh".into(), "-c".into(), install_sh],
                )?;
                let _ = fs::remove_file(&host_apk);
                if rc2 != 0 || !out2.contains("Success") {
                    bail!(
                        "pm install baize-capsule.apk failed after reinstall (rc={rc2}): {}",
                        out2.trim()
                    );
                }
            } else {
                let _ = fs::remove_file(&host_apk);
                bail!(
                    "pm install baize-capsule.apk failed (rc={rc}): {}",
                    out.trim()
                );
            }
        } else {
            let _ = fs::remove_file(&host_apk);
        }

        // 2. Persist com.baize.capsule's kernel UID to host-only `/run/baize-android/capsule.uid`
        //    so `aginx-channels` and `aginx-term` can authenticate peers via `SO_PEERCRED`.
        let pkg_list_host = cfg
            .state_dir
            .join("runtime/rootfs/data/system/packages.list");
        let capsule_uid = fs::read_to_string(&pkg_list_host)
            .ok()
            .and_then(|raw| parse_capsule_uid_from_packages_list(&raw))
            .or_else(|| {
                exec_capture_in_container(
                    cfg,
                    &[
                        "/system/bin/sh".into(),
                        "-c".into(),
                        format!("grep '^{CAPSULE_PKG} ' /data/system/packages.list 2>/dev/null || true"),
                    ],
                )
                .ok()
                .and_then(|(_, s)| parse_capsule_uid_from_packages_list(&s))
            });
        if let Some(uid) = capsule_uid {
            let _ = fs::create_dir_all(&cfg.run_dir);
            let uid_file = cfg.run_dir.join("capsule.uid");
            let _ = fs::write(&uid_file, format!("{uid}\n"));
            let _ = fs::set_permissions(&uid_file, fs::Permissions::from_mode(0o644));
        }

        // 3. Apply lean SystemUI settings & activate HOME + NotificationListener + IME as uid=2000
        let settings_script = format!(
            "{}\n{}",
            generate_baize_settings_script(),
            generate_baize_capsule_activate_script()
        );
        let (set_rc, set_out) = exec_capture_as_shell(
            cfg,
            &["/system/bin/sh".into(), "-c".into(), settings_script],
        )?;
        if set_rc != 0 {
            bail!(
                "capsule settings/activation script failed (rc={set_rc}): {}",
                set_out.trim()
            );
        }

        // 4. Verify live HOME, NotificationListener, and default IME BEFORE disabling Launcher3/LatinIME
        let (_, home_out) = exec_capture_as_shell(
            cfg,
            &[
                "/system/bin/cmd".into(),
                "package".into(),
                "resolve-activity".into(),
                "--brief".into(),
                "-a".into(),
                "android.intent.action.MAIN".into(),
                "-c".into(),
                "android.intent.category.HOME".into(),
            ],
        )?;
        let home_activity = home_out
            .lines()
            .rev()
            .find(|l| l.contains('/'))
            .unwrap_or("")
            .trim()
            .to_string();

        let (_, notif_out) = exec_capture_as_shell(
            cfg,
            &[
                "/system/bin/settings".into(),
                "get".into(),
                "secure".into(),
                "enabled_notification_listeners".into(),
            ],
        )?;
        let notif_listener_active = notif_out.contains("com.baize.capsule")
            && notif_out.contains("BaizeNotifListener");

        let (_, ime_out) = exec_capture_as_shell(
            cfg,
            &[
                "/system/bin/settings".into(),
                "get".into(),
                "secure".into(),
                "default_input_method".into(),
            ],
        )?;
        let default_ime = ime_out.trim().to_string();

        let home_ok = home_activity == CAPSULE_HOME_ACTIVITY
            || home_activity == "com.baize.capsule/com.baize.capsule.BaizeHomeActivity";
        let ime_ok = default_ime == CAPSULE_IME_ID;

        // 5. Disable idle bloat; disable Launcher3 & LatinIME ONLY if BaizeCapsule HOME & IME are verified active
        let mut disable_cmd = String::from("CNT=0\n");
        let pkgs_iter: Vec<&str> = if home_ok && ime_ok {
            BLOAT_SYSTEM_PACKAGES
                .iter()
                .chain(CAPSULE_REPLACED_PACKAGES.iter())
                .copied()
                .collect()
        } else {
            BLOAT_SYSTEM_PACKAGES.to_vec()
        };
        for pkg in pkgs_iter {
            disable_cmd.push_str(&format!(
                "if pm disable-user --user 0 '{pkg}' >/dev/null 2>&1; then am force-stop '{pkg}' >/dev/null 2>&1 || true; CNT=$((CNT+1)); fi\n"
            ));
        }
        disable_cmd.push_str(
            "mkdir -p /data/misc/baize && echo 2 > /data/misc/baize/.slimmed_v2\necho $CNT\n",
        );
        let (_, cnt_out) = exec_capture_in_container(
            cfg,
            &["/system/bin/sh".into(), "-c".into(), disable_cmd],
        )?;
        let disabled_count = cnt_out
            .lines()
            .last()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0);

        let _ = crate::apps::sync_installed_apps(cfg);

        Ok(CapsuleSetupReport {
            ok: home_ok && notif_listener_active && ime_ok && capsule_uid.is_some(),
            apk_bytes: BAIZE_CAPSULE_APK.len(),
            package: CAPSULE_PKG.to_string(),
            capsule_uid,
            home_activity,
            notif_listener_active,
            default_ime,
            disabled_count,
        })
    }
}

#[cfg(not(target_os = "linux"))]
mod linux_impl {
    use super::*;
    use anyhow::{bail, Result};

    pub fn setup_capsule(_cfg: &ContainerConfig) -> Result<CapsuleSetupReport> {
        bail!("aginx-android capsule-setup is Linux-only")
    }

    pub fn status(cfg: &ContainerConfig) -> ContainerStatus {
        ContainerStatus {
            state: "stopped".to_string(),
            init_pid: None,
            adb_endpoint: format!("{GUEST_IP}:{}", cfg.adb_port),
            memory_bytes: None,
            data_dir: cfg.data_dir.to_string_lossy().to_string(),
            runtime: None,
        }
    }
    pub fn userdata_img_path(cfg: &ContainerConfig) -> std::path::PathBuf {
        cfg.data_dir
            .parent()
            .unwrap_or(&cfg.data_dir)
            .join("userdata.img")
    }
    pub fn start(_cfg: &ContainerConfig) -> Result<ContainerStatus> {
        bail!("aginx-android start is Linux-only")
    }
    pub fn freeze(_cfg: &ContainerConfig, _do_freeze: bool) -> Result<ContainerStatus> {
        bail!("aginx-android freeze/thaw is Linux-only")
    }
    pub fn stop(cfg: &ContainerConfig) -> Result<ContainerStatus> {
        Ok(status(cfg))
    }
    pub fn exec_in_container(_cfg: &ContainerConfig, _cmd: &[String]) -> Result<i32> {
        bail!("aginx-android exec is Linux-only")
    }
    pub fn exec_in_container_as_shell(_cfg: &ContainerConfig, _cmd: &[String]) -> Result<i32> {
        bail!("aginx-android exec is Linux-only")
    }
    pub fn exec_capture_in_container(_cfg: &ContainerConfig, _cmd: &[String]) -> Result<(i32, String)> {
        bail!("aginx-android exec is Linux-only")
    }
    pub fn exec_capture_as_shell(_cfg: &ContainerConfig, _cmd: &[String]) -> Result<(i32, String)> {
        bail!("aginx-android exec is Linux-only")
    }
}

pub use linux_impl::{
    exec_capture_as_shell, exec_capture_in_container, exec_in_container,
    exec_in_container_as_shell, freeze, setup_capsule, start, status, stop, userdata_img_path,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forbidden_cap_mask_strips_sys_boot_module_rawio_time_and_preserves_net_admin() {
        let m = forbidden_cap_mask_lo();
        // Positive: CAP_SYS_BOOT (22), CAP_SYS_MODULE (16), CAP_SYS_RAWIO (17), CAP_SYS_TIME (25) MUST be cleared
        assert_ne!(m & (1 << 22), 0, "CAP_SYS_BOOT must be dropped");
        assert_ne!(m & (1 << 16), 0, "CAP_SYS_MODULE must be dropped");
        assert_ne!(m & (1 << 17), 0, "CAP_SYS_RAWIO must be dropped");
        assert_ne!(m & (1 << 25), 0, "CAP_SYS_TIME must be dropped");
        // Negative: CAP_NET_ADMIN (12), CAP_SYS_ADMIN (21), CAP_SETUID (7) MUST NOT be stripped
        assert_eq!(m & (1 << 12), 0, "CAP_NET_ADMIN must remain");
        assert_eq!(m & (1 << 21), 0, "CAP_SYS_ADMIN must remain");
        assert_eq!(m & (1 << 7), 0, "CAP_SETUID must remain");
    }

    #[test]
    fn resolve_container_dns_prefers_host_ipv4_and_filters_loopback_and_ipv6() {
        // Positive: keeps real host IPv4 DNS and appends China public fallbacks
        let dns = resolve_container_dns_servers(
            "# comment\nnameserver 127.0.0.53\nnameserver ::1\nnameserver 192.168.1.1\n",
        );
        assert_eq!(dns, vec!["192.168.1.1", "223.5.5.5", "119.29.29.29"]);

        // Negative: empty or loopback-only resolv.conf falls back cleanly to AliDNS + DNSPod
        let fb = resolve_container_dns_servers("nameserver 127.0.0.1\nnameserver 0.0.0.0\n");
        assert_eq!(fb, vec!["223.5.5.5", "119.29.29.29"]);
    }

    #[test]
    fn merge_android_environ_lines_parses_android13_bootclasspath_and_ignores_comments() {
        let mut pairs = vec![("ANDROID_ROOT".to_string(), "/system".to_string())];
        merge_android_environ_lines(
            &mut pairs,
            "# comment\non early-init\n    export BOOTCLASSPATH /apex/core-oj.jar:/system/framework/framework.jar\n    export ANDROID_ROOT /system_override\n    export EMPTY_ONLY\n",
        );
        assert!(pairs
            .iter()
            .any(|(k, v)| k == "BOOTCLASSPATH" && v.contains("framework.jar")));
        assert!(pairs
            .iter()
            .any(|(k, v)| k == "ANDROID_ROOT" && v == "/system_override"));
        assert!(!pairs.iter().any(|(k, _)| k == "EMPTY_ONLY"));
    }

    #[test]
    fn parse_capsule_uid_extracts_valid_app_uid_and_rejects_system_or_missing() {
        let raw = "com.tencent.mm 10125 0 /data/user/0/com.tencent.mm\n\
                   com.baize.capsule 10011 0 /data/user/0/com.baize.capsule default:targetSdkVersion=33\n";
        assert_eq!(parse_capsule_uid_from_packages_list(raw), Some(10011));
        assert_eq!(
            parse_capsule_uid_from_packages_list("com.baize.capsule 1000 0 /system\n"),
            None
        );
        assert_eq!(
            parse_capsule_uid_from_packages_list("com.tencent.mm 10125 0 /data/user/0/com.tencent.mm\n"),
            None
        );
    }
}
