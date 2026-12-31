//! hwd — the device profile reader (D14: 机型是数据，不是代码).
//!
//! The single legal source for every machine-specific fact the platform
//! crates consume. No crate may hardcode a machine constant; they read it
//! here instead. The profile is data shipped inside the baked image at
//! `/etc/aginx/device.toml`; on dev hosts set `AGINX_DEVICE_TOML` to a
//! real `devices/<codename>/device.toml`.
//!
//! D14 law 2: there is NO default machine. A missing or malformed profile
//! is always a hard error — a fallback would be a hidden machine
//! assumption leaking back into the platform.
//!
//! Schema sections marked "registered" (`update`, `slots`, `paths.wlan`,
//! `paths.drm_card`) are parsed and carried but not yet consumed by any
//! platform code — they exist so the data has a home before the code
//! catches up. Everything else is live wiring (D14 — devices/README.md).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// Where the baked image carries the profile (build-rootfs.sh injects it).
pub const DEVICE_TOML_PATH: &str = "/etc/aginx/device.toml";
/// Dev-host override: point at a real `devices/<codename>/device.toml`.
pub const DEVICE_TOML_ENV: &str = "AGINX_DEVICE_TOML";

/// Registered `device.boot_style` values accepted by the platform bake and
/// porting gates (D14).
pub const KNOWN_BOOT_STYLES: &[&str] = &[
    "vendor-boot",
    "raw-boot",
    "armbian-ride",
    "pmos-ride",
];

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Device {
    pub device: DeviceSection,
    pub panel: Panel,
    pub input: Input,
    /// Optional capability (Tier 2). Omitted = no audio hardware configured.
    #[serde(default)]
    pub audio: Audio,
    /// Optional per-device tuning flags/argv tails.
    #[serde(default)]
    pub quirks: Quirks,
    /// Optional CPU core affinity lists.
    #[serde(default)]
    pub affinity: Affinity,
    /// Optional capability (Tier 3). Omitted = no camera hardware configured.
    #[serde(default)]
    pub camera: Camera,
    pub paths: Paths,
    /// Optional USB gadget / ADB metadata.
    #[serde(default)]
    pub adb: Adb,
    /// Wall-clock display timezone, a POSIX TZ string (e.g. "CST-8"). The
    /// kernel clock is UTC (ntpd truth); the two `date` spawns that format
    /// time for humans (voice `status_text`, term `selfnet_greet`) pass
    /// this through TZ. POSIX form only — the bionic-static busybox parses
    /// these without tzdata, but named zones ("Asia/Shanghai") and
    /// /etc/localtime are NOT honored (09-10 device probe).
    pub tz: String,
    /// [v1] registered only — dual-frozen with the first-gen trampoline.
    pub update: Option<UpdateSection>,
    /// [v1] registered only — the slot method name, not the mechanism.
    pub slots: Option<Slots>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceSection {
    /// Must equal the `devices/<codename>/` directory name.
    pub name: String,
    pub model: String,
    /// Grouping reference; drives nothing.
    pub soc: String,
    pub kernel: String,
    /// e.g. "vendor-boot" vs a dtbo-style chain — values per device.
    pub boot_style: String,
}

/// Panel geometry for non-DRM consumers only. Runtime display size is
/// DRM-enumerated truth; `width`/`height` here feed the voice HTML pins,
/// cam `--aspect` and host tests. `touch_max_*` is the native touch
/// sensor range the TouchReader scales from.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    pub width: u32,
    pub height: u32,
    pub touch_max_x: u32,
    pub touch_max_y: u32,
    /// Optional top-left punch-hole camera inset in reference 1080p px (e.g. `126` on Pixel 5; `0` otherwise).
    #[serde(default)]
    pub cutout_left: u32,
    /// Optional extra top notch inset in reference 1080p px (`0` = standard status bar).
    #[serde(default)]
    pub cutout_top: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    /// Optional push-to-talk / volume-key bindings (Tier 2 voice).
    #[serde(default)]
    pub ptt: InputPtt,
    pub term: InputTerm,
}

/// voice/ptt.rs — volume-down + power (push-to-talk) and volume-up (eye).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct InputPtt {
    pub device: String,
    pub volume_up_device: String,
    pub key_volume_down: u16,
    pub key_volume_up: u16,
    pub key_power: u16,
}

/// term/main.rs — touch + power event nodes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct InputTerm {
    pub touch_device: String,
    pub power_device: String,
}

/// voice/audio.rs — bare-ioctl PCM pair. `channels = 1` is the capture
/// mono law (M42a); `playback_dup_mono` in `[quirks]` decides whether
/// speak() must copy L=R.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Audio {
    pub capture_pcm: String,
    pub playback_pcm: String,
    pub rate: u32,
    pub channels: u32,
    pub playback_channels: u32,
    pub volume_min: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Quirks {
    /// QUIN_TDM needs L=R copied into both channels; a codec with a real
    /// stereo path (WCD9340) sets this false.
    pub playback_dup_mono: bool,
    /// Full argv tail for the resident eye viewfinder (cam-shot).
    pub eye_stream_args: Vec<String>,
    /// Cam-shot argv tail for the QR blind-shot path.
    pub qr_scan_args: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Affinity {
    pub cam_cores: Vec<u32>,
    pub ui_cores: Vec<u32>,
    pub big_cores: Vec<u32>,
}

/// Sensor timing/registers/calibration live in `devices/<codename>/cam/`
/// C sources; only the numbers other crates need are here.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Camera {
    pub rear_sensor: String,
    pub dark_gain: u32,
    pub dark_dgain: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Paths {
    pub power_supply: String,
    /// [v1] registered.
    pub wlan: Option<String>,
    /// [v1] registered.
    pub drm_card: Option<String>,
}

/// [v1] registered only. The SWAP/BAK/STATE offsets are dual-frozen with
/// the first-gen trampoline; single-sided parameterization would break
/// the update flow's rollback story (D14 exemption — devices/README.md).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateSection {
    pub layout: UpdateLayout,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateLayout {
    pub swap_offset_gib: u64,
    pub backup_offset_gib: u64,
    pub state_offset_gib: u64,
}

/// [v1] registered only — the slot method name (e.g. "per-lun-gpt").
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slots {
    pub method: String,
    pub luns: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Adb {
    pub serial: String,
    pub fastboot_serial: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("hwd: missing {0} — image baked without a device profile")]
    Missing(PathBuf),
    #[error("hwd: cannot read {0}")]
    Io(PathBuf, #[source] std::io::Error),
    #[error("hwd: bad device profile {0}")]
    Parse(PathBuf, #[source] toml::de::Error),
}

/// The path the profile is read from: `AGINX_DEVICE_TOML` wins (dev
/// hosts), else the baked-in `/etc/aginx/device.toml`.
pub fn default_path() -> PathBuf {
    std::env::var_os(DEVICE_TOML_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEVICE_TOML_PATH))
}

pub fn from_path(path: &Path) -> Result<Device, ProfileError> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            ProfileError::Missing(path.to_path_buf())
        } else {
            ProfileError::Io(path.to_path_buf(), e)
        }
    })?;
    toml::from_str(&text).map_err(|e| ProfileError::Parse(path.to_path_buf(), e))
}

static PROFILE: OnceLock<Device> = OnceLock::new();

/// Process-wide profile. Hard-exits (fixed D14 message) when absent or
/// malformed — there is no default machine to fall back to.
pub fn load_or_exit() -> &'static Device {
    PROFILE.get_or_init(|| match from_path(&default_path()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    })
}

/// Runtime interaction shell chosen automatically from hardware capabilities (D14/D18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ShellMode {
    /// Display-equipped handheld (Phone Shell: self-built DRM + voice + `/home/ui/`).
    Phone,
    /// Headless box/server (Terminal Shell: CLI/TUI + remote channels).
    Terminal,
}

/// Hardware bring-up certification tier for open device porting (see `PORTING.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum DeviceTier {
    /// Tier 0: Boots Linux kernel + rootfs + ADB/SSH reachable.
    Tier0,
    /// Tier 1: Minimal usable baize device (Phone: DRM + touch + keys + net + battery;
    /// Box: headless network + SSH/relay).
    Tier1,
    /// Tier 2: Tier 1 + ALSA audio + GPU acceleration (Vulkan/Turnip or render node).
    Tier2,
    /// Tier 3: Tier 2 + camera backend (`aginx-cam-shot` / V4L2) and/or cellular modem.
    Tier3,
}

impl DeviceTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            DeviceTier::Tier0 => "tier0",
            DeviceTier::Tier1 => "tier1",
            DeviceTier::Tier2 => "tier2",
            DeviceTier::Tier3 => "tier3",
        }
    }
}

impl ShellMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ShellMode::Phone => "phone",
            ShellMode::Terminal => "terminal",
        }
    }

    /// Corresponding L4 Omarchy default profile name under `/etc/aginx/profiles/<name>.toml`.
    pub fn profile_name(&self) -> &'static str {
        match self {
            ShellMode::Phone => "phone",
            ShellMode::Terminal => "box",
        }
    }
}

/// Hardware capability profile derived purely from `/etc/aginx/device.toml`.
/// Zero machine-name checks — drives shell selection and default service startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Capabilities {
    pub has_display: bool,
    pub has_touch: bool,
    pub has_audio: bool,
    pub has_camera: bool,
    pub has_battery: bool,
    pub shell_mode: ShellMode,
}

impl Device {
    /// Derive hardware capabilities from this device's data profile (D14/D18).
    pub fn capabilities(&self) -> Capabilities {
        let has_display = self.panel.width > 0 && self.panel.height > 0;
        let has_touch = !self.input.term.touch_device.trim().is_empty();
        let has_audio = !self.audio.capture_pcm.trim().is_empty()
            || !self.audio.playback_pcm.trim().is_empty();
        let has_camera = !self.camera.rear_sensor.trim().is_empty();
        let has_battery = !self.paths.power_supply.trim().is_empty();
        let shell_mode = if has_display {
            ShellMode::Phone
        } else {
            ShellMode::Terminal
        };
        Capabilities {
            has_display,
            has_touch,
            has_audio,
            has_camera,
            has_battery,
            shell_mode,
        }
    }

    /// Declared target tier implied by this `device.toml` profile alone
    /// (static contract; live runtime certification is performed by `baize-hwcheck`).
    pub fn declared_tier(&self) -> DeviceTier {
        let caps = self.capabilities();
        if caps.shell_mode == ShellMode::Terminal {
            return DeviceTier::Tier1;
        }
        if !(caps.has_display && caps.has_touch) {
            return DeviceTier::Tier0;
        }
        if caps.has_audio && caps.has_camera {
            DeviceTier::Tier3
        } else if caps.has_audio {
            DeviceTier::Tier2
        } else {
            DeviceTier::Tier1
        }
    }

    /// Validate schema-level invariants that TOML deserialization alone does not
    /// enforce (used by `baize-hwcheck --host-only` and CI PR gates).
    /// Returns a list of human-readable contract violations (empty = valid).
    pub fn validate(&self, expected_dir_name: Option<&str>) -> Vec<String> {
        let mut errs = Vec::new();
        let name = self.device.name.trim();
        if name.is_empty() {
            errs.push("[device].name must not be empty".into());
        } else if !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            errs.push(format!(
                "[device].name '{name}' must use lowercase ASCII [a-z0-9_-]"
            ));
        }
        if let Some(dir) = expected_dir_name {
            if dir != name {
                errs.push(format!(
                    "[device].name '{name}' must match directory name '{dir}'"
                ));
            }
        }
        if self.device.model.trim().is_empty() {
            errs.push("[device].model must not be empty".into());
        }
        if self.device.soc.trim().is_empty() {
            errs.push("[device].soc must not be empty".into());
        }
        if self.device.kernel.trim().is_empty() {
            errs.push("[device].kernel must not be empty".into());
        }
        if !KNOWN_BOOT_STYLES.contains(&self.device.boot_style.as_str()) {
            errs.push(format!(
                "[device].boot_style '{}' is not registered (expected one of: {})",
                self.device.boot_style,
                KNOWN_BOOT_STYLES.join(", ")
            ));
        }
        if self.tz.trim().is_empty() {
            errs.push("tz must not be empty (POSIX TZ string, e.g. \"CST-8\" or \"UTC0\")".into());
        }
        if (self.panel.width == 0) != (self.panel.height == 0) {
            errs.push(format!(
                "[panel] width ({}) and height ({}) must either both be >0 or both be 0",
                self.panel.width, self.panel.height
            ));
        }
        let has_touch = !self.input.term.touch_device.trim().is_empty();
        if has_touch
            && (self.panel.width == 0
                || self.panel.height == 0
                || self.panel.touch_max_x == 0
                || self.panel.touch_max_y == 0)
        {
            errs.push(
                "[input.term].touch_device is set, so [panel] width/height/touch_max_x/touch_max_y must all be >0"
                    .into(),
            );
        }
        let has_cap = !self.audio.capture_pcm.trim().is_empty();
        let has_play = !self.audio.playback_pcm.trim().is_empty();
        if (has_cap || has_play) && self.audio.rate == 0 {
            errs.push("[audio].rate must be >0 when capture_pcm or playback_pcm is set".into());
        }
        if has_cap && self.audio.channels == 0 {
            errs.push("[audio].channels must be >0 when capture_pcm is set".into());
        }
        if has_play && self.audio.playback_channels == 0 {
            errs.push("[audio].playback_channels must be >0 when playback_pcm is set".into());
        }
        errs
    }
}

/// Read `capacity` from a sysfs power_supply directory.
/// Empty path or unreadable node → `None`. Never invent 0%.
pub fn battery_pct(power_supply: &str) -> Option<u8> {
    let p = power_supply.trim();
    if p.is_empty() {
        return None;
    }
    std::fs::read_to_string(format!("{p}/capacity"))
        .ok()
        .and_then(|s| s.trim().parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redfin() -> Device { // D14-exempt: reads the real committed profile
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../devices/redfin/device.toml"); // D14-exempt: schema-truth fixture
        from_path(&p).expect("real redfin profile must parse") // D14-exempt
    }

    /// The schema and the real device data stay in lockstep: this reads
    /// the actual committed profile, not a fixture copy.
    #[test]
    fn redfin_profile_is_schema_truth() { // D14-exempt: schema-truth test
        let d = redfin(); // D14-exempt: schema-truth fixture
        assert_eq!(d.device.name, "redfin"); // D14-exempt: asserts real device data
        assert_eq!(d.device.boot_style, "vendor-boot"); // D14-exempt
        assert_eq!((d.panel.width, d.panel.height), (1080, 2340)); // D14-exempt
        assert_eq!((d.panel.touch_max_x, d.panel.touch_max_y), (1080, 2340)); // D14-exempt
        assert_eq!(d.panel.cutout_left, 126);
        assert_eq!(d.panel.cutout_top, 0);
        assert_eq!(d.input.ptt.device, "/dev/input/event1"); // D14-exempt
        assert_eq!(d.input.ptt.volume_up_device, "/dev/input/event0"); // D14-exempt
        assert_eq!(d.input.ptt.key_volume_down, 114); // D14-exempt
        assert_eq!(d.input.ptt.key_volume_up, 115); // D14-exempt
        assert_eq!(d.input.ptt.key_power, 116); // D14-exempt
        assert_eq!(d.input.term.touch_device, "/dev/input/event2"); // D14-exempt
        assert_eq!(d.input.term.power_device, "/dev/input/event1"); // D14-exempt
        assert_eq!(d.audio.rate, 48000); // D14-exempt
        assert_eq!(d.audio.channels, 1); // D14-exempt
        assert_eq!(d.audio.playback_channels, 2); // D14-exempt
        assert_eq!(d.audio.volume_min, 20); // D14-exempt
        assert!(d.quirks.playback_dup_mono); // D14-exempt
        assert!(d.quirks.eye_stream_args.contains(&"--rot".into())); // D14-exempt
        assert!(d.quirks.eye_stream_args.contains(&"90".into())); // D14-exempt
        assert_eq!(d.affinity.cam_cores, vec![6, 7]); // D14-exempt
        assert_eq!(d.affinity.ui_cores, vec![0, 1, 2, 3, 4, 5]); // D14-exempt
        assert_eq!(d.affinity.big_cores, vec![6, 7]); // D14-exempt
        assert_eq!(d.camera.rear_sensor, "imx481"); // D14-exempt
        assert_eq!((d.camera.dark_gain, d.camera.dark_dgain), (16, 2)); // D14-exempt
        assert_eq!(
            d.paths.power_supply,
            "/sys/class/power_supply/battery"
        ); // D14-exempt
        assert_eq!(d.adb.serial, "aginxosredfin"); // D14-exempt
        assert_eq!(d.tz, "CST-8"); // D14-exempt: display TZ (kernel clock stays UTC)
    }

    #[test]
    fn battery_pct_empty_path_is_none() {
        assert_eq!(battery_pct(""), None);
        assert_eq!(battery_pct("   "), None);
    }

    #[test]
    fn battery_pct_reads_capacity_file() {
        let dir = std::env::temp_dir().join(format!("hwd-bat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("capacity"), "97\n").unwrap();
        assert_eq!(battery_pct(dir.to_str().unwrap()), Some(97));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn battery_pct_missing_node_is_none() {
        assert_eq!(battery_pct("/no/such/power_supply"), None);
    }

    /// [v1] registered sections parse and carry their data.
    #[test]
    fn registered_v1_sections_parse() {
        let d = redfin(); // D14-exempt: schema-truth fixture
        let u = d.update.as_ref().expect("update registered"); // D14-exempt
        assert_eq!(u.layout.swap_offset_gib, 8); // D14-exempt
        assert_eq!(u.layout.backup_offset_gib, 32); // D14-exempt
        assert_eq!(u.layout.state_offset_gib, 64); // D14-exempt
        let s = d.slots.as_ref().expect("slots registered"); // D14-exempt
        assert_eq!(s.method, "per-lun-gpt"); // D14-exempt
        assert_eq!(s.luns.len(), 6); // D14-exempt
        assert_eq!(d.paths.wlan.as_deref(), Some("wlan0")); // D14-exempt
    }

    /// D14 law 2: a missing profile is the fixed fail-fast message.
    #[test]
    fn missing_profile_has_fixed_message() {
        let err = from_path(Path::new("/definitely/not/a/profile.toml"))
            .expect_err("must fail");
        assert!(
            err.to_string().contains("image baked without a device profile"),
            "got: {err}"
        );
    }

    /// D14 law 2: no hidden defaults — a profile missing a wired section
    /// must fail to parse, never silently fall back.
    #[test]
    fn no_hidden_defaults() {
        let minimal = "[device]\nname = \"x\"\n";
        let err = toml::from_str::<Device>(minimal).expect_err("must fail");
        assert!(err.to_string().contains("missing field"));
    }

    /// Typos in the data file surface as parse errors (deny_unknown_fields).
    #[test]
    fn unknown_fields_are_rejected() {
        let bad = "[device]\nname = \"x\"\nnmae = \"typo\"\n";
        assert!(toml::from_str::<Device>(bad).is_err());
    }

    #[test]
    fn phone_device_resolves_phone_shell_capabilities() {
        let d = redfin(); // D14-exempt: schema-truth fixture
        let caps = d.capabilities();
        assert!(caps.has_display);
        assert!(caps.has_touch);
        assert!(caps.has_audio);
        assert!(caps.has_camera);
        assert!(caps.has_battery);
        assert_eq!(caps.shell_mode, ShellMode::Phone);
        assert_eq!(caps.shell_mode.as_str(), "phone");
    }

    #[test]
    fn headless_box_resolves_terminal_shell_capabilities() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../devices/panther-x2/device.toml"); // D14-exempt: schema-truth fixture
        let d = from_path(&p).expect("real panther-x2 profile must parse"); // D14-exempt
        let caps = d.capabilities();
        assert!(!caps.has_display);
        assert!(!caps.has_touch);
        assert!(!caps.has_audio);
        assert!(!caps.has_camera);
        assert!(!caps.has_battery);
        assert_eq!(caps.shell_mode, ShellMode::Terminal);
        assert_eq!(caps.shell_mode.as_str(), "terminal");
    }

    /// Negative boundary: partial zero geometry (width=0 or height=0) must NOT enable Phone Shell.
    #[test]
    fn zero_panel_dimension_falls_back_to_terminal() {
        let mut d = redfin(); // D14-exempt: schema-truth fixture
        d.panel.width = 0;
        assert!(!d.capabilities().has_display);
        assert_eq!(d.capabilities().shell_mode, ShellMode::Terminal);
    }

    /// Tier 1 minimal phone profile: optional Tier 2/3 sections ([audio], [camera],
    /// [quirks], [affinity], [adb], [input.ptt]) may be omitted cleanly without
    /// breaking D14 law 2 (required sections remain strictly mandatory).
    #[test]
    fn tier1_minimal_phone_profile_parses_and_validates() {
        let toml_str = r#"
tz = "CST-8"

[device]
name = "sample-phone"
model = "Sample Phone"
soc = "qcom-generic"
kernel = "6.12.0-mainline"
boot_style = "pmos-ride"

[panel]
width = 720
height = 1600
touch_max_x = 720
touch_max_y = 1600

[input.term]
touch_device = "/dev/input/by-path/touch"
power_device = "/dev/input/by-path/pwrkey"

[paths]
power_supply = "/sys/class/power_supply/battery"
wlan = "wlan0"
drm_card = "/dev/dri/card0"
"#;
        let d: Device = toml::from_str(toml_str).expect("Tier 1 minimal profile must parse");
        assert!(d.validate(Some("sample-phone")).is_empty());
        let caps = d.capabilities();
        assert!(caps.has_display);
        assert!(caps.has_touch);
        assert!(!caps.has_audio);
        assert!(!caps.has_camera);
        assert!(caps.has_battery);
        assert_eq!(caps.shell_mode, ShellMode::Phone);
        assert_eq!(d.declared_tier(), DeviceTier::Tier1);
    }

    /// Negative tests for Device::validate() invariants.
    #[test]
    fn validate_rejects_bad_boot_style_dir_mismatch_and_broken_geometry() {
        let mut d = redfin(); // D14-exempt: schema-truth fixture
        assert!(d.validate(Some("redfin")).is_empty()); // D14-exempt

        // Wrong directory name
        let errs = d.validate(Some("other-phone"));
        assert!(
            errs.iter().any(|e| e.contains("must match directory name")),
            "expected dir mismatch error, got: {errs:?}"
        );

        // Unregistered boot_style
        d.device.boot_style = "magic-boot".into();
        let errs = d.validate(Some("redfin")); // D14-exempt
        assert!(
            errs.iter().any(|e| e.contains("boot_style")),
            "expected boot_style error, got: {errs:?}"
        );
        d.device.boot_style = "pmos-ride".into();

        // Half-zero panel
        d.panel.width = 0;
        let errs = d.validate(Some("redfin")); // D14-exempt
        assert!(
            errs.iter().any(|e| e.contains("must either both be >0")),
            "expected half-zero panel error, got: {errs:?}"
        );
    }

    /// All committed device profiles (including `_template`) must parse and pass validate().
    #[test]
    fn all_committed_device_profiles_pass_validation() {
        let devices_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../devices");
        let mut count = 0;
        for entry in std::fs::read_dir(&devices_dir).expect("read devices/") {
            let entry = entry.expect("dir entry");
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let toml_path = p.join("device.toml");
            if !toml_path.is_file() {
                continue;
            }
            let dir_name = p.file_name().unwrap().to_str().unwrap();
            let d = from_path(&toml_path)
                .unwrap_or_else(|e| panic!("devices/{dir_name}/device.toml failed to parse: {e}"));
            let errs = d.validate(Some(dir_name));
            assert!(
                errs.is_empty(),
                "devices/{dir_name}/device.toml failed validation: {errs:?}"
            );
            count += 1;
        }
        assert!(count >= 4, "expected at least 4 committed device profiles, got {count}");
    }
}
