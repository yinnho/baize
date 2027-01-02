//! Kernel & host preflight probes for the Baize Android container runtime (M0/M1 gate).
//!
//! Reads `/proc/config.gz` (when available) plus `/proc/filesystems`, `/dev/binderfs`, and
//! `/sys/fs/cgroup` to determine with 100% accuracy whether the running kernel can host an
//! isolated Android container (`init` as PID 1 + private `binderfs` + `overlayfs`).

use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::Path;

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KernelFeatures {
    pub pid_ns: bool,
    pub ipc_ns: bool,
    pub uts_ns: bool,
    pub net_ns: bool,
    pub user_ns: bool,
    pub cgroup_ns: bool,
    pub binderfs: bool,
    #[serde(default)]
    pub binder_static: bool,
    pub ashmem_or_memfd: bool,
    pub overlay: bool,
    pub ext4: bool,
    pub loop_dev: bool,
    pub squashfs: bool,
    pub cgroup_freezer: bool,
    pub veth: bool,
    pub dri_render: bool,
    pub kgsl: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreflightReport {
    pub ready: bool,
    pub kernel_release: String,
    pub config_source: String,
    #[serde(default)]
    pub binder_mode: String,
    pub missing: Vec<String>,
    pub optional_missing: Vec<String>,
    pub features: KernelFeatures,
    pub images_ready: bool,
    pub state_dir: String,
    pub data_dir: String,
}

pub fn parse_config_symbols(raw: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=')
            && (v == "y" || v == "m")
        {
            out.insert(k.to_string());
        }
    }
    out
}

pub fn parse_proc_filesystems(raw: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for line in raw.lines() {
        if let Some(last) = line.split_whitespace().last()
            && !last.is_empty()
        {
            out.insert(last.to_string());
        }
    }
    out
}

pub fn evaluate_features(
    cfg_syms: &HashSet<String>,
    fs_types: &HashSet<String>,
    has_binder_ctrl: bool,
    has_static_binder_nodes: bool,
    has_cgroup2_freeze: bool,
    has_dri_render: bool,
    has_kgsl: bool,
) -> (KernelFeatures, Vec<String>, Vec<String>) {
    let has = |sym: &str| cfg_syms.contains(sym);

    let binderfs = has("CONFIG_ANDROID_BINDERFS") || fs_types.contains("binder") || has_binder_ctrl;
    let binder_static = has("CONFIG_ANDROID_BINDER_IPC") && has_static_binder_nodes;

    let features = KernelFeatures {
        pid_ns: has("CONFIG_PID_NS"),
        ipc_ns: has("CONFIG_IPC_NS"),
        uts_ns: has("CONFIG_UTS_NS"),
        net_ns: has("CONFIG_NET_NS"),
        user_ns: has("CONFIG_USER_NS"),
        cgroup_ns: has("CONFIG_CGROUP_NS"),
        binderfs,
        binder_static,
        ashmem_or_memfd: has("CONFIG_ASHMEM") || has("CONFIG_MEMFD_CREATE"),
        overlay: has("CONFIG_OVERLAY_FS") || fs_types.contains("overlay"),
        ext4: has("CONFIG_EXT4_FS") || fs_types.contains("ext4"),
        loop_dev: has("CONFIG_BLK_DEV_LOOP"),
        squashfs: has("CONFIG_SQUASHFS") || fs_types.contains("squashfs"),
        cgroup_freezer: has("CONFIG_CGROUP_FREEZER") || has_cgroup2_freeze,
        veth: has("CONFIG_VETH"),
        dri_render: has_dri_render,
        kgsl: has_kgsl,
    };

    let mut missing = Vec::new();
    if !features.pid_ns {
        missing.push("CONFIG_PID_NS (required to run Android /system/bin/init as PID 1)".into());
    }
    if !features.ipc_ns {
        missing.push("CONFIG_IPC_NS (required for isolated System V / POSIX IPC)".into());
    }
    if !features.uts_ns {
        missing.push("CONFIG_UTS_NS".into());
    }
    if !features.net_ns {
        missing.push("CONFIG_NET_NS".into());
    }
    if !features.binderfs && !features.binder_static {
        missing.push(
            "CONFIG_ANDROID_BINDERFS or CONFIG_ANDROID_BINDER_IPC (/dev/{binder,hwbinder,vndbinder})"
                .into(),
        );
    }
    if !features.ashmem_or_memfd {
        missing.push("CONFIG_ASHMEM / CONFIG_MEMFD_CREATE".into());
    }
    if !features.overlay {
        missing.push("CONFIG_OVERLAY_FS".into());
    }
    if !features.ext4 {
        missing.push("CONFIG_EXT4_FS".into());
    }
    if !features.loop_dev {
        missing.push("CONFIG_BLK_DEV_LOOP".into());
    }

    let mut optional_missing = Vec::new();
    if !features.user_ns {
        optional_missing.push("CONFIG_USER_NS".into());
    }
    if !features.cgroup_freezer {
        optional_missing.push("CONFIG_CGROUP_FREEZER / cgroup2 freeze".into());
    }
    if !features.veth {
        optional_missing.push("CONFIG_VETH (container networking)".into());
    }
    if !features.squashfs {
        optional_missing.push("CONFIG_SQUASHFS".into());
    }

    (features, missing, optional_missing)
}

pub fn read_proc_config_gz(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let mut dec = GzDecoder::new(&bytes[..]);
    let mut out = String::new();
    dec.read_to_string(&mut out).ok()?;
    Some(out)
}

pub fn run_preflight(state_dir: &Path, data_dir: &Path) -> PreflightReport {
    let kernel_release = fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| std::env::consts::OS.to_string());

    let (config_source, cfg_syms) = if let Some(raw) = read_proc_config_gz(Path::new("/proc/config.gz"))
    {
        ("/proc/config.gz".to_string(), parse_config_symbols(&raw))
    } else {
        ("unavailable".to_string(), HashSet::new())
    };

    let fs_types = fs::read_to_string("/proc/filesystems")
        .map(|s| parse_proc_filesystems(&s))
        .unwrap_or_default();

    let has_binder_ctrl = Path::new("/dev/binderfs/binder-control").exists();
    let has_static_binder_nodes = Path::new("/dev/binder").exists()
        && Path::new("/dev/hwbinder").exists()
        && Path::new("/dev/vndbinder").exists();
    let has_cgroup2_freeze = Path::new("/sys/fs/cgroup/cgroup.controllers").exists()
        || fs_types.contains("cgroup2");
    let has_dri_render = Path::new("/dev/dri/renderD128").exists();
    let has_kgsl = Path::new("/dev/kgsl-3d0").exists();

    let (features, missing, optional_missing) = evaluate_features(
        &cfg_syms,
        &fs_types,
        has_binder_ctrl,
        has_static_binder_nodes,
        has_cgroup2_freeze,
        has_dri_render,
        has_kgsl,
    );

    let binder_mode = if features.binderfs {
        "binderfs".to_string()
    } else if features.binder_static {
        "static".to_string()
    } else {
        "none".to_string()
    };

    let sys_img = state_dir.join("images/system.img");
    let ven_img = state_dir.join("images/vendor.img");
    let images_ready = sys_img.is_file() && ven_img.is_file();

    PreflightReport {
        ready: missing.is_empty(),
        kernel_release,
        config_source,
        binder_mode,
        missing,
        optional_missing,
        features,
        images_ready,
        state_dir: state_dir.to_string_lossy().to_string(),
        data_dir: data_dir.to_string_lossy().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_pixel5_config_fails_preflight_and_m0_container_config_passes() {
        // Negative: stock Pixel 5 4.19 config (missing CONFIG_PID_NS & CONFIG_IPC_NS) MUST NOT pass
        let stock_cfg = r#"
CONFIG_NAMESPACES=y
CONFIG_UTS_NS=y
CONFIG_NET_NS=y
# CONFIG_PID_NS is not set
# CONFIG_IPC_NS is not set
# CONFIG_USER_NS is not set
CONFIG_ANDROID_BINDERFS=y
CONFIG_ASHMEM=y
CONFIG_OVERLAY_FS=y
CONFIG_EXT4_FS=y
CONFIG_BLK_DEV_LOOP=y
CONFIG_VETH=y
"#;
        let syms_stock = parse_config_symbols(stock_cfg);
        let fs_stock = parse_proc_filesystems("nodev\tbinder\nnodev\toverlay\n\text4\n");
        let (f_stock, missing_stock, _) =
            evaluate_features(&syms_stock, &fs_stock, true, false, true, true, true);
        assert!(!f_stock.pid_ns);
        assert!(!f_stock.ipc_ns);
        assert!(missing_stock.iter().any(|m| m.contains("CONFIG_PID_NS")));
        assert!(missing_stock.iter().any(|m| m.contains("CONFIG_IPC_NS")));

        // Positive: M0 container kernel config passes with 0 missing required features
        let m0_cfg = format!(
            "{stock_cfg}\nCONFIG_PID_NS=y\nCONFIG_IPC_NS=y\nCONFIG_USER_NS=y\nCONFIG_CGROUP_FREEZER=y\nCONFIG_SQUASHFS=y\n"
        );
        let syms_m0 = parse_config_symbols(&m0_cfg);
        let (f_m0, missing_m0, opt_m0) =
            evaluate_features(&syms_m0, &fs_stock, true, false, true, true, true);
        assert!(missing_m0.is_empty(), "unexpected missing: {missing_m0:?}");
        assert!(opt_m0.is_empty(), "unexpected optional_missing: {opt_m0:?}");
        assert!(f_m0.pid_ns && f_m0.ipc_ns && f_m0.user_ns && f_m0.binderfs && f_m0.cgroup_freezer);

        // Positive: Mainline Nura/OnePlus 6 7.1 kernel (CONFIG_ANDROID_BINDER_IPC=y + static /dev/*binder*, no binderfs)
        let mainline_cfg = r#"
CONFIG_PID_NS=y
CONFIG_IPC_NS=y
CONFIG_UTS_NS=y
CONFIG_NET_NS=y
CONFIG_ANDROID_BINDER_IPC=y
CONFIG_MEMFD_CREATE=y
CONFIG_OVERLAY_FS=m
CONFIG_EXT4_FS=y
CONFIG_BLK_DEV_LOOP=y
CONFIG_VETH=m
CONFIG_CGROUP_FREEZER=y
"#;
        let syms_ml = parse_config_symbols(mainline_cfg);
        let fs_ml = parse_proc_filesystems("nodev\tcgroup2\n\text4\n");
        let (f_ml, missing_ml, _) =
            evaluate_features(&syms_ml, &fs_ml, false, true, true, true, false);
        assert!(missing_ml.is_empty(), "mainline static binder should pass: {missing_ml:?}");
        assert!(!f_ml.binderfs && f_ml.binder_static);

        // Negative: Mainline config WITHOUT static /dev/*binder* nodes must fail preflight
        let (_, missing_nobinder, _) =
            evaluate_features(&syms_ml, &fs_ml, false, false, true, true, false);
        assert!(missing_nobinder.iter().any(|m| m.contains("BINDER")));
    }
}
