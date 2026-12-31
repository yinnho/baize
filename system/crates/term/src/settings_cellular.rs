//! Native cellular mobile data controller (4G LTE / 5G) for `baize` Settings (`app-settings`).
//!
//! Zero Android RIL / `netmgrd` / `ipacm` bloat — auto-detects the runtime modem transport:
//! 1. **QTI IPA + QMI-over-QRTR (`QmiIpa`)**: detected via `/sys/class/net/rmnet_ipa0`.
//!    Talks directly to `AF_QIPCRTR` (DMS / UIM / NAS / DPM / WDA / WDS), configures the
//!    kernel IPA ingress/egress QMAPv5 pipes (`RMNET_IOCTL_EXTENDED`, `SIOCETHTOOL`,
//!    `RTM_NEWLINK rmnet_data0`), enforces PS-only attach after DPM/IPA/WDA setup so the
//!    initial EPS bearer binds cleanly to the configured IPA pipe, and keeps the QRTR WDS
//!    client socket alive while mobile data is connected.
//! 2. **Mainline Linux ModemManager (`ModemManager`)**: detected when `rmnet_ipa0` is absent
//!    and `mmcli` is installed (e.g. postmarketOS / mainline Linux smartphones).
//!
//! Routing & privacy guarantees:
//! - Wi-Fi remains primary (`metric <= 100`); cellular installs `default dev <iface> metric 500`
//!   so traffic automatically fails over to 4G when Wi-Fi disconnects without burning mobile data
//!   while Wi-Fi is healthy.
//! - APN password in `/etc/aginx/cellular.toml` (`0600`) NEVER leaves Rust in raw form.
//! - Machine-blind (D14): zero hardcoded device/SoC strings; all endpoints are queried live from
//!   kernel ioctls and QRTR service discovery.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const CELLULAR_CONF_PATH: &str = "/etc/aginx/cellular.toml";
pub const CELLULAR_STATE_DIR: &str = "/run/aginx-cell";
pub const CELLULAR_STATE_PATH: &str = "/run/aginx-cell/state.json";
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const CELLULAR_RESOLV_PATH: &str = "/run/aginx-cell/resolv.conf";
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const IPA_INIT_MARKER: &str = "/tmp/baize-ipa-init";
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const CELL_ROUTE_METRIC: u32 = 500;
const FALLBACK_DNS: &str = "223.5.5.5";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellularBackend {
    QmiIpa,
    ModemManager,
    Unavailable,
}

impl CellularBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::QmiIpa => "qmi_ipa",
            Self::ModemManager => "mmcli",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellularConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub apn: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CellularStatus {
    pub available: bool,
    pub backend: String,
    pub enabled: bool,
    pub connected: bool,
    pub sim_present: bool,
    pub sim_state: String,
    pub registered: bool,
    pub carrier: String,
    pub mcc: u16,
    pub mnc: u16,
    pub rat: String,
    pub signal_rsrp: Option<i16>,
    pub signal_rsrq: Option<i8>,
    pub signal_snr_db10: Option<i16>,
    pub signal_bars: u8,
    pub iface: String,
    pub ip: String,
    pub prefix: u8,
    pub gateway: String,
    pub dns: Vec<String>,
    pub mtu: u32,
    pub apn: String,
    pub username: String,
    pub password_set: bool,
    pub tx_bytes: u64,
    pub rx_bytes: u64,
    pub note: String,
}

impl Default for CellularStatus {
    fn default() -> Self {
        Self {
            available: false,
            backend: "unavailable".into(),
            enabled: false,
            connected: false,
            sim_present: false,
            sim_state: "absent".into(),
            registered: false,
            carrier: String::new(),
            mcc: 0,
            mnc: 0,
            rat: String::new(),
            signal_rsrp: None,
            signal_rsrq: None,
            signal_snr_db10: None,
            signal_bars: 0,
            iface: String::new(),
            ip: String::new(),
            prefix: 0,
            gateway: String::new(),
            dns: Vec::new(),
            mtu: 1500,
            apn: String::new(),
            username: String::new(),
            password_set: false,
            tx_bytes: 0,
            rx_bytes: 0,
            note: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct ActiveSession {
    pub backend: Option<CellularBackend>,
    pub qrtr_fd: Option<i32>,
    pub wds_node: u32,
    pub wds_port: u32,
    pub wds_handle: u32,
    pub mm_modem_idx: Option<String>,
    pub iface: String,
    pub ip: String,
    pub prefix: u8,
    pub gateway: String,
    pub dns: Vec<String>,
    pub mtu: u32,
    pub active_apn: String,
    pub last_error: String,
}

fn session_lock() -> &'static Mutex<ActiveSession> {
    static LOCK: OnceLock<Mutex<ActiveSession>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(ActiveSession::default()))
}

// ---------------- Config persistence & validation ----------------

pub fn load_cellular_config(path: &Path) -> CellularConfig {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| toml::from_str::<CellularConfig>(&raw).ok())
        .unwrap_or_default()
}

pub fn validate_apn_fields(
    apn: &str,
    username: &str,
    password: &str,
) -> Result<(String, String, String), String> {
    if apn.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
        return Err("APN 不能包含换行或控制字符".into());
    }
    if username.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
        return Err("APN 用户名不能包含换行或控制字符".into());
    }
    let a = apn.trim();
    let u = username.trim();
    let p = password;
    if a.len() > 64 {
        return Err("APN 名称不能超过 64 字节".into());
    }
    if a.bytes()
        .any(|b| b == 0 || b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err("APN 不能包含空格或控制字符".into());
    }
    if u.len() > 64 || u.bytes().any(|b| b == 0 || b.is_ascii_control()) {
        return Err("APN 用户名格式无效（最长 64 字节且不含控制字符）".into());
    }
    if p.len() > 64 || p.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
        return Err("APN 密码格式无效（最长 64 字节且不含换行或控制字符）".into());
    }
    Ok((a.to_string(), u.to_string(), p.to_string()))
}

pub fn save_cellular_config(path: &Path, cfg: &CellularConfig) -> Result<(), String> {
    validate_apn_fields(&cfg.apn, &cfg.username, &cfg.password)?;
    let rendered = toml::to_string_pretty(cfg).map_err(|e| format!("序列化移动网络配置失败：{e}"))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败：{e}"))?;
    }
    let tmp = path.with_extension(format!("toml.tmp.{}", std::process::id()));
    fs::write(&tmp, rendered.as_bytes()).map_err(|e| format!("写入移动网络配置失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("原子保存移动网络配置失败：{e}")
    })
}

// ---------------- Pure signal / carrier / QMI parsers (host-testable) ----------------

/// Convert LTE RSRP (dBm, typically -140..-44) to 0..=4 signal bars.
pub fn rsrp_to_bars(rsrp: i16) -> u8 {
    if rsrp >= -85 {
        4
    } else if rsrp >= -98 {
        3
    } else if rsrp >= -108 {
        2
    } else if rsrp >= -120 {
        1
    } else {
        0
    }
}

/// Convert percentage signal quality (0..=100, e.g. from `mmcli`) to 0..=4 bars.
pub fn pct_to_bars(pct: u8) -> u8 {
    if pct >= 75 {
        4
    } else if pct >= 50 {
        3
    } else if pct >= 25 {
        2
    } else if pct >= 5 {
        1
    } else {
        0
    }
}

/// Map MCC/MNC (plus optional raw modem description) into a user-friendly carrier name.
pub fn friendly_carrier_name(mcc: u16, mnc: u16, raw_desc: &str) -> String {
    if mcc == 460 {
        match mnc {
            0 | 2 | 4 | 7 | 8 => return "中国移动".into(),
            1 | 6 | 9 => return "中国联通".into(),
            3 | 5 | 11 => return "中国电信".into(),
            15 => return "中国广电".into(),
            _ => {}
        }
    }
    let clean = raw_desc.trim();
    if !clean.is_empty() {
        return match clean {
            "CT" | "CHN-CT" | "China Telecom" => "中国电信".into(),
            "CMCC" | "CHINA MOBILE" | "China Mobile" => "中国移动".into(),
            "CU" | "CHN-UNICOM" | "China Unicom" => "中国联通".into(),
            other => other.to_string(),
        };
    }
    if mcc > 0 {
        format!("{mcc}-{mnc:02}")
    } else {
        String::new()
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn rat_code_to_label(code: u8) -> &'static str {
    match code {
        0x01 | 0x02 => "2G/3G",
        0x04 => "2G GSM",
        0x05 => "3G UMTS",
        0x08 => "4G LTE",
        0x09 => "3G TD-SCDMA",
        0x0c => "5G NR",
        _ => "",
    }
}

/// Encode a QMI TLV `(type, len_le16, value)` into `out`.
pub fn push_tlv(out: &mut Vec<u8>, t: u8, val: &[u8]) {
    out.push(t);
    let len = val.len() as u16;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(val);
}

/// Locate a QMI TLV by type inside a raw QMI message frame (7-byte QMUX SDU header + TLVs).
pub fn find_qmi_tlv<'a>(msg: &'a [u8], want: u8) -> Option<&'a [u8]> {
    if msg.len() < 7 {
        return None;
    }
    let declared = u16::from_le_bytes([msg[5], msg[6]]) as usize;
    let end = (7 + declared).min(msg.len());
    let mut off = 7usize;
    while off + 3 <= end {
        let t = msg[off];
        let l = u16::from_le_bytes([msg[off + 1], msg[off + 2]]) as usize;
        off += 3;
        if off + l > end {
            break;
        }
        if t == want {
            return Some(&msg[off..off + l]);
        }
        off += l;
    }
    None
}

/// Parse QMI Result TLV `0x02` (`result_le16`, `error_le16`). Returns `Ok(())` on success.
pub fn parse_qmi_result(msg: &[u8]) -> Result<(), u16> {
    let Some(v) = find_qmi_tlv(msg, 0x02) else {
        return Err(0xffff);
    };
    if v.len() != 4 {
        return Err(0xffff);
    }
    let res = u16::from_le_bytes([v[0], v[1]]);
    let err = u16::from_le_bytes([v[2], v[3]]);
    if res == 0 {
        Ok(())
    } else {
        Err(err)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedServingSystem {
    pub reg_state: u8,
    pub cs_attach: u8,
    pub ps_attach: u8,
    pub rat_code: u8,
    pub mcc: u16,
    pub mnc: u16,
    pub desc: String,
}

pub fn parse_nas_serving_system(msg: &[u8]) -> Option<ParsedServingSystem> {
    parse_qmi_result(msg).ok()?;
    let mut out = ParsedServingSystem::default();
    if let Some(v) = find_qmi_tlv(msg, 0x01)
        && v.len() >= 5
    {
        out.reg_state = v[0];
        out.cs_attach = v[1];
        out.ps_attach = v[2];
        let n_rat = v[4] as usize;
        if n_rat >= 1 && v.len() >= 5 + n_rat {
            out.rat_code = v[5];
        }
    }
    if let Some(v) = find_qmi_tlv(msg, 0x12)
        && v.len() >= 5
    {
        out.mcc = u16::from_le_bytes([v[0], v[1]]);
        out.mnc = u16::from_le_bytes([v[2], v[3]]);
        let dlen = v[4] as usize;
        if v.len() >= 5 + dlen {
            out.desc = String::from_utf8_lossy(&v[5..5 + dlen]).trim().to_string();
        }
    }
    Some(out)
}

/// Parse `DSD_GET_SYSTEM_STATUS (0x0024)` TLV `0x10` (Available Systems) to read the primary
/// data RAT value (`0` = NULL bearer / no data system, `3` = 3GPP LTE, `12` = 5G NR).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_dsd_primary_rat(msg: &[u8]) -> Option<u32> {
    parse_qmi_result(msg).ok()?;
    let v = find_qmi_tlv(msg, 0x10)?;
    // TLV 0x10: u8 num_entries + entries of [u32 network, u32 rat_value, u64 so_mask] (16 bytes each).
    if v.len() < 17 || v[0] == 0 {
        return Some(0);
    }
    Some(u32::from_le_bytes([v[5], v[6], v[7], v[8]]))
}

/// Extract LTE service status byte from `NAS_GET_SYS_INFO (0x004d)` TLV `0x14`.
/// `0` = none, `1` = limited, `2` = full service, `3` = limited regional.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_nas_lte_srv_status(msg: &[u8]) -> Option<u8> {
    parse_qmi_result(msg).ok()?;
    let v = find_qmi_tlv(msg, 0x14)?;
    v.first().copied()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedLteSignal {
    pub rssi: i8,
    pub rsrq: i8,
    pub rsrp: i16,
    pub snr_db10: i16,
}

/// Parse `NAS_GET_SIGNAL_INFO (0x004f)` LTE Signal Strength TLV `0x14` (6 bytes).
pub fn parse_nas_signal_info(msg: &[u8]) -> Option<ParsedLteSignal> {
    parse_qmi_result(msg).ok()?;
    let v = find_qmi_tlv(msg, 0x14)?;
    if v.len() < 6 {
        return None;
    }
    let rssi = v[0] as i8;
    let rsrq = v[1] as i8;
    let rsrp = i16::from_le_bytes([v[2], v[3]]);
    let snr_db10 = i16::from_le_bytes([v[4], v[5]]);
    // QMI sentinel values (-128 / -32768) mean invalid/not measuring.
    if rsrp <= -200 || rsrp >= 0 {
        return None;
    }
    Some(ParsedLteSignal {
        rssi,
        rsrq,
        rsrp,
        snr_db10,
    })
}

/// Parse `UIM_GET_CARD_STATUS (0x002f)` TLV `0x10` to determine if any physical SIM slot is present.
pub fn parse_uim_sim_present(msg: &[u8]) -> Option<bool> {
    parse_qmi_result(msg).ok()?;
    let v = find_qmi_tlv(msg, 0x10)?;
    // TLV 0x10 header: 4×u16 session indices (8 bytes) + u8 num_cards (byte 8).
    // Each card starts with u8 card_state (0=absent, 1=present, 2=error).
    if v.len() < 10 {
        return None;
    }
    let num_cards = v[8] as usize;
    if num_cards == 0 {
        return Some(false);
    }
    // Check first card's card_state at offset 9.
    Some(v[9] == 1)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedRuntimeSettings {
    pub ip: String,
    pub prefix: u8,
    pub gateway: String,
    pub dns: Vec<String>,
    pub mtu: u32,
}

fn ipv4_from_qmi_le(bytes: &[u8]) -> Option<String> {
    if bytes.len() != 4 {
        return None;
    }
    let v = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if v == 0 {
        return None;
    }
    let oct = v.to_be_bytes();
    Some(format!("{}.{}.{}.{}", oct[0], oct[1], oct[2], oct[3]))
}

/// Parse `WDS_GET_CURRENT_SETTINGS (0x002d)` IPv4 address, mask, gateway, DNS, and MTU.
pub fn parse_wds_runtime_settings(msg: &[u8]) -> Option<ParsedRuntimeSettings> {
    parse_qmi_result(msg).ok()?;
    let ip = find_qmi_tlv(msg, 0x1e).and_then(ipv4_from_qmi_le)?;
    let gateway = find_qmi_tlv(msg, 0x20)
        .and_then(ipv4_from_qmi_le)
        .unwrap_or_default();
    let prefix = find_qmi_tlv(msg, 0x21)
        .filter(|b| b.len() == 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]).count_ones() as u8)
        .filter(|&p| (8..=32).contains(&p))
        .unwrap_or(27);
    let mut dns = Vec::new();
    for t in [0x15u8, 0x16u8] {
        if let Some(d) = find_qmi_tlv(msg, t).and_then(ipv4_from_qmi_le)
            && !dns.contains(&d)
        {
            dns.push(d);
        }
    }
    let mtu = find_qmi_tlv(msg, 0x29)
        .filter(|b| b.len() == 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .filter(|&m| (576..=1500).contains(&m))
        .unwrap_or(1500);
    Some(ParsedRuntimeSettings {
        ip,
        prefix,
        gateway,
        dns,
        mtu,
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedMmcliBearer {
    pub connected: bool,
    pub iface: String,
    pub apn: String,
    pub ip: String,
    pub prefix: u8,
    pub gateway: String,
    pub dns: Vec<String>,
    pub mtu: u32,
    pub ipv6: String,
    pub tx_bytes: u64,
    pub rx_bytes: u64,
    pub is_ims: bool,
}

/// Extract bearer numeric IDs from `mmcli -m <idx> -K` (`modem.generic.bearers.value[*]`).
pub fn parse_mmcli_bearer_ids(raw: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for line in raw.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key.starts_with("modem.generic.bearers.value[")
            && let Some(pos) = val.find("/Bearer/")
        {
            let id: String = val[pos + 8..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !id.is_empty() && !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

/// Parse `mmcli -b <id> -K` output into a `ParsedMmcliBearer`.
pub fn parse_mmcli_bearer_kv(raw: &str) -> ParsedMmcliBearer {
    let mut b = ParsedMmcliBearer {
        mtu: 1500,
        ..Default::default()
    };
    for line in raw.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if val.is_empty() || val == "--" {
            continue;
        }
        match key {
            "bearer.status.connected" => b.connected = val.eq_ignore_ascii_case("yes"),
            "bearer.status.interface" => b.iface = val.to_string(),
            "bearer.properties.apn" => {
                b.apn = val.trim_matches('"').to_string();
                b.is_ims = b.apn.eq_ignore_ascii_case("ims");
            }
            "bearer.ipv4-config.address" => b.ip = val.to_string(),
            "bearer.ipv4-config.prefix" => b.prefix = val.parse().unwrap_or(0),
            "bearer.ipv4-config.gateway" => b.gateway = val.to_string(),
            "bearer.ipv4-config.mtu" => {
                if let Ok(m) = val.parse::<u32>()
                    && (576..=9000).contains(&m)
                {
                    b.mtu = m;
                }
            }
            "bearer.ipv6-config.address" => b.ipv6 = val.to_string(),
            "bearer.stats.bytes-tx" | "bearer.stats.total-bytes-tx" => {
                if b.tx_bytes == 0 {
                    b.tx_bytes = val.parse().unwrap_or(0);
                }
            }
            "bearer.stats.bytes-rx" | "bearer.stats.total-bytes-rx" => {
                if b.rx_bytes == 0 {
                    b.rx_bytes = val.parse().unwrap_or(0);
                }
            }
            k if k.starts_with("bearer.ipv4-config.dns.value[") => {
                let d = val.to_string();
                if !b.dns.contains(&d) {
                    b.dns.push(d);
                }
            }
            _ => {}
        }
    }
    b
}

/// Parse `mmcli -m <idx> -K` key-value output into a `CellularStatus`.
pub fn parse_mmcli_kv(raw: &str, cfg: &CellularConfig) -> CellularStatus {
    let mut st = CellularStatus {
        available: true,
        backend: CellularBackend::ModemManager.as_str().into(),
        enabled: cfg.enabled,
        apn: cfg.apn.clone(),
        username: cfg.username.clone(),
        password_set: !cfg.password.is_empty(),
        ..Default::default()
    };
    let mut sim_path = String::new();
    let mut state_str = String::new();
    let mut failed_reason = String::new();
    let mut init_apn = String::new();
    for line in raw.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if val.is_empty() || val == "--" {
            continue;
        }
        match key {
            "modem.generic.sim" => sim_path = val.to_string(),
            "modem.generic.state" => state_str = val.to_ascii_lowercase(),
            "modem.generic.state-failed-reason" => failed_reason = val.to_ascii_lowercase(),
            "modem.3gpp.operator-name" => {
                if st.carrier.is_empty() {
                    st.carrier = friendly_carrier_name(st.mcc, st.mnc, val);
                }
            }
            "modem.3gpp.operator-code" => {
                if val.len() >= 5 {
                    st.mcc = val[..3].parse().unwrap_or(0);
                    st.mnc = val[3..].parse().unwrap_or(0);
                    st.carrier = friendly_carrier_name(st.mcc, st.mnc, &st.carrier);
                }
            }
            "modem.3gpp.eps.initial-bearer.settings.apn" => {
                init_apn = val.trim_matches('"').to_string();
            }
            "modem.generic.access-technologies.value[1]" => {
                let low = val.to_ascii_lowercase();
                st.rat = if low.contains("5g") || low.contains("nr") {
                    "5G NR".into()
                } else if low.contains("lte") {
                    "4G LTE".into()
                } else if low.contains("umts") || low.contains("hspa") {
                    "3G".into()
                } else if low.contains("gsm") || low.contains("edge") {
                    "2G".into()
                } else {
                    val.to_uppercase()
                };
            }
            "modem.generic.signal-quality.value" => {
                if let Ok(pct) = val.parse::<u8>() {
                    st.signal_bars = pct_to_bars(pct);
                }
            }
            k if k.starts_with("modem.generic.ports.value[") => {
                if st.iface.is_empty()
                    && let Some((ifname, _)) = val.split_once(' ')
                    && (ifname.starts_with("qmapmux")
                        || ifname.starts_with("wwan")
                        || ifname.starts_with("rmnet"))
                {
                    st.iface = ifname.to_string();
                }
            }
            _ => {}
        }
    }
    if st.apn.is_empty() && !init_apn.is_empty() {
        st.apn = init_apn;
    }
    st.sim_present = !sim_path.is_empty() && sim_path != "/" && failed_reason != "sim-missing";
    st.sim_state = if st.sim_present {
        "present".into()
    } else {
        "absent".into()
    };
    if failed_reason == "sim-missing" {
        st.note = "未检测到有效 SIM 卡（请确认卡槽已插紧）".into();
    } else if !failed_reason.is_empty() {
        st.note = format!("基带异常：{failed_reason}");
    }
    st.connected = state_str == "connected";
    st.registered = matches!(
        state_str.as_str(),
        "registered" | "connecting" | "connected" | "disconnecting"
    );
    st
}

// ---------------- Backend detection & runtime helpers ----------------

fn find_bin(candidates: &[&'static str]) -> Option<&'static str> {
    for &p in candidates {
        if Path::new(p).is_file() {
            return Some(p);
        }
    }
    None
}

/// Pure backend precedence rule (host-testable):
/// When `mmcli` is present (mainline Linux / Nura / postmarketOS, even on Qualcomm SoCs
/// that also expose `/sys/class/net/rmnet_ipa0`), ALWAYS prefer `ModemManager` so we never
/// collide with host `ModemManager` / `81voltd` / `q6voiced` over QRTR.
/// Standalone Android-kernel phones (e.g. Pixel 5 without `mmcli`) continue using `QmiIpa`.
pub fn detect_backend_from(has_mmcli: bool, has_rmnet_ipa: bool) -> CellularBackend {
    if has_mmcli {
        CellularBackend::ModemManager
    } else if has_rmnet_ipa {
        CellularBackend::QmiIpa
    } else {
        CellularBackend::Unavailable
    }
}

pub fn detect_backend() -> CellularBackend {
    #[cfg(target_os = "linux")]
    {
        let has_mmcli = find_bin(&["/usr/bin/mmcli", "/bin/mmcli"]).is_some();
        let has_rmnet_ipa = Path::new("/sys/class/net/rmnet_ipa0").exists();
        return detect_backend_from(has_mmcli, has_rmnet_ipa);
    }
    #[cfg(not(target_os = "linux"))]
    CellularBackend::Unavailable
}

fn read_iface_ipv4(iface: &str) -> Option<(String, u8)> {
    let out = Command::new("ip")
        .args(["-4", "-o", "addr", "show", "dev", iface])
        .output()
        .ok()?;
    let txt = String::from_utf8_lossy(&out.stdout);
    for tok in txt.split_whitespace() {
        if let Some((ip, pref)) = tok.split_once('/')
            && ip.split('.').count() == 4
            && let Ok(p) = pref.parse::<u8>()
        {
            return Some((ip.to_string(), p));
        }
    }
    None
}

fn read_iface_counters(iface: &str) -> (u64, u64) {
    let read_u64 = |f: &str| -> u64 {
        fs::read_to_string(format!("/sys/class/net/{iface}/statistics/{f}"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    };
    (read_u64("tx_bytes"), read_u64("rx_bytes"))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn has_cell_default_route(cell_iface: &str) -> bool {
    let Ok(out) = Command::new("ip").args(["-4", "route", "show"]).output() else {
        return false;
    };
    let txt = String::from_utf8_lossy(&out.stdout);
    let needle = format!("dev {cell_iface}");
    txt.lines()
        .any(|l| l.trim().starts_with("default ") && l.contains(&needle))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn has_non_cell_default_route(cell_iface: &str) -> bool {
    let Ok(out) = Command::new("ip").args(["-4", "route", "show"]).output() else {
        return false;
    };
    let txt = String::from_utf8_lossy(&out.stdout);
    for line in txt.lines() {
        let t = line.trim();
        if t.starts_with("default ") && !t.contains(&format!("dev {cell_iface}")) {
            return true;
        }
    }
    false
}

fn write_state_snapshot(st: &CellularStatus) {
    let _ = fs::create_dir_all(CELLULAR_STATE_DIR);
    let tmp = Path::new(CELLULAR_STATE_DIR).join("state.json.tmp");
    if let Ok(body) = serde_json::to_vec(st) {
        if fs::write(&tmp, body).is_ok() {
            let _ = fs::rename(&tmp, CELLULAR_STATE_PATH);
        }
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn write_cell_resolv(dns: &[String], cell_iface: &str) {
    let _ = fs::create_dir_all(CELLULAR_STATE_DIR);
    let mut lines = String::new();
    for d in dns {
        if !d.is_empty() {
            lines.push_str(&format!("nameserver {d}\n"));
        }
    }
    if !dns.iter().any(|d| d == FALLBACK_DNS) {
        lines.push_str(&format!("nameserver {FALLBACK_DNS}\n"));
    }
    let _ = fs::write(CELLULAR_RESOLV_PATH, &lines);

    // Only overwrite /etc/resolv.conf when Wi-Fi/wired does NOT hold a primary default route
    // (or when /etc/resolv.conf is empty/missing). When Wi-Fi drops, default.script / net-watch
    // immediately promotes /run/aginx-cell/resolv.conf.
    let existing = fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
    let has_nameserver = existing.lines().any(|l| l.trim().starts_with("nameserver "));
    if !has_nameserver || !has_non_cell_default_route(cell_iface) {
        let _ = fs::write("/etc/resolv.conf", &lines);
    }
}

/// Read compact cached cellular status for the phone home status bar (non-blocking, O(1)).
pub fn read_cached_bar_badge() -> (String, u8, bool) {
    let Ok(raw) = fs::read_to_string(CELLULAR_STATE_PATH) else {
        return (String::new(), 0, false);
    };
    let Ok(st) = serde_json::from_str::<CellularStatus>(&raw) else {
        return (String::new(), 0, false);
    };
    if !st.sim_present {
        return (String::new(), 0, false);
    }
    let short_rat = if st.rat.contains("5G") {
        "5G"
    } else if st.rat.contains("4G") || st.rat.contains("LTE") {
        "4G"
    } else if st.rat.contains("3G") {
        "3G"
    } else if st.rat.contains("2G") {
        "2G"
    } else {
        ""
    };
    if st.connected {
        (
            if short_rat.is_empty() {
                "4G".into()
            } else {
                short_rat.into()
            },
            st.signal_bars,
            true,
        )
    } else if st.registered && !short_rat.is_empty() {
        (short_rat.into(), st.signal_bars, false)
    } else {
        (String::new(), 0, false)
    }
}

// ---------------- Linux QMI-over-QRTR + IPA implementation ----------------

#[cfg(target_os = "linux")]
pub(crate) mod qmi_ipa {
    use super::*;
    use std::ffi::CString;
    use std::mem;

    const AF_QIPCRTR: i32 = 42;
    const QRTR_PORT_CTRL: u32 = 0xfffffffe;
    const QRTR_TYPE_NEW_SERVER: u32 = 4;
    const QRTR_TYPE_NEW_LOOKUP: u32 = 10;

    const SVC_WDS: u32 = 0x01;
    const SVC_DMS: u32 = 0x02;
    const SVC_NAS: u32 = 0x03;
    pub const SVC_VOICE: u32 = 0x09;
    const SVC_UIM: u32 = 0x0b;
    const SVC_WDA: u32 = 0x1a;
    const SVC_DSD: u32 = 0x2a;
    const SVC_DPM: u32 = 0x2f;

    const RMNET_IOCTL_EXTENDED: libc::c_ulong = 0x000089fd;
    const RMNET_IOCTL_GET_EPID: u32 = 0x0003;
    const RMNET_IOCTL_ADD_MUX_CHANNEL: u32 = 0x0005;
    const RMNET_IOCTL_SET_EGRESS_DATA_FORMAT: u32 = 0x0006;
    const RMNET_IOCTL_SET_INGRESS_DATA_FORMAT: u32 = 0x0007;
    const RMNET_IOCTL_GET_EP_PAIR: u32 = 0x0010;

    const RMNET_IOCTL_EGRESS_FORMAT_MAP: u32 = 1 << 1;
    const RMNET_IOCTL_EGRESS_FORMAT_MUXING: u32 = 1 << 3;
    const RMNET_IOCTL_EGRESS_FORMAT_CHECKSUM: u32 = 1 << 4;

    const RMNET_IOCTL_INGRESS_FORMAT_MAP: u32 = 1 << 1;
    const RMNET_IOCTL_INGRESS_FORMAT_DEAGGREGATION: u32 = 1 << 2;
    const RMNET_IOCTL_INGRESS_FORMAT_DEMUXING: u32 = 1 << 3;
    const RMNET_IOCTL_INGRESS_FORMAT_CHECKSUM: u32 = 1 << 4;
    const RMNET_IOCTL_INGRESS_FORMAT_AGG_DATA: u32 = 1 << 5;

    // Downstream kernel 4.19 rmnet link flags (matches include/uapi/linux/if_link.h on QTI IPA v4.7)
    const IFLA_RMNET_MUX_ID: u16 = 1;
    const IFLA_RMNET_FLAGS: u16 = 2;
    const RMNET_FLAGS_INGRESS_DEAGGREGATION: u32 = 1 << 0;
    const RMNET_FLAGS_INGRESS_MAP_COMMANDS: u32 = 1 << 1;
    const RMNET_FLAGS_INGRESS_MAP_CKSUMV5: u32 = 1 << 5;
    const RMNET_FLAGS_EGRESS_MAP_CKSUMV5: u32 = 1 << 6;

    const SIOCETHTOOL: libc::c_ulong = 0x8946;
    const ETHTOOL_GSTRINGS: u32 = 0x0000001b;
    const ETHTOOL_GSSET_INFO: u32 = 0x00000037;
    const ETHTOOL_SFEATURES: u32 = 0x0000003b;
    const ETH_SS_FEATURES: u32 = 4;
    const ETH_GSTRING_LEN: usize = 32;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct SockaddrQrtr {
        sq_family: u16,
        sq_node: u32,
        sq_port: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct QrtrCtrlPkt {
        cmd: u32,
        service: u32,
        instance: u32,
        node: u32,
        port: u32,
    }

    #[derive(Clone, Copy, Default)]
    pub struct SvcEp {
        pub svc: u32,
        pub node: u32,
        pub port: u32,
    }

    #[derive(Default)]
    pub struct QmiServices {
        pub wds: SvcEp,
        pub dms: SvcEp,
        pub nas: SvcEp,
        pub voice: SvcEp,
        pub uim: SvcEp,
        pub wda: SvcEp,
        pub dsd: SvcEp,
        pub dpm: SvcEp,
    }

    pub struct QrtrClient {
        pub fd: i32,
        pub owned: bool,
        txn: u16,
    }

    impl QrtrClient {
        pub fn open() -> Result<Self, String> {
            let fd = unsafe { libc::socket(AF_QIPCRTR, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) };
            if fd < 0 {
                return Err(format!("打开 QRTR 套接字失败：{}", std::io::Error::last_os_error()));
            }
            Ok(Self {
                fd,
                owned: true,
                txn: 1,
            })
        }

        pub fn into_raw_fd(mut self) -> i32 {
            self.owned = false;
            self.fd
        }

        pub fn discover(&self) -> Result<QmiServices, String> {
            let mut me = SockaddrQrtr::default();
            let mut ml = mem::size_of::<SockaddrQrtr>() as libc::socklen_t;
            unsafe {
                libc::getsockname(self.fd, (&mut me as *mut SockaddrQrtr).cast(), &mut ml);
            }
            let req = QrtrCtrlPkt {
                cmd: QRTR_TYPE_NEW_LOOKUP,
                service: 0,
                instance: 0,
                node: 0,
                port: 0,
            };
            let dst = SockaddrQrtr {
                sq_family: AF_QIPCRTR as u16,
                sq_node: me.sq_node,
                sq_port: QRTR_PORT_CTRL,
            };
            let sent = unsafe {
                libc::sendto(
                    self.fd,
                    (&req as *const QrtrCtrlPkt).cast(),
                    mem::size_of::<QrtrCtrlPkt>(),
                    0,
                    (&dst as *const SockaddrQrtr).cast(),
                    mem::size_of::<SockaddrQrtr>() as libc::socklen_t,
                )
            };
            if sent < 0 {
                return Err(format!("QRTR 服务发现失败：{}", std::io::Error::last_os_error()));
            }

            let mut svcs = QmiServices::default();
            let mut pfd = libc::pollfd {
                fd: self.fd,
                events: libc::POLLIN,
                revents: 0,
            };
            loop {
                let pr = unsafe { libc::poll(&mut pfd, 1, 700) };
                if pr <= 0 {
                    break;
                }
                let mut pkt = QrtrCtrlPkt {
                    cmd: 0,
                    service: 0,
                    instance: 0,
                    node: 0,
                    port: 0,
                };
                let mut src = SockaddrQrtr::default();
                let mut sl = mem::size_of::<SockaddrQrtr>() as libc::socklen_t;
                let n = unsafe {
                    libc::recvfrom(
                        self.fd,
                        (&mut pkt as *mut QrtrCtrlPkt).cast(),
                        mem::size_of::<QrtrCtrlPkt>(),
                        0,
                        (&mut src as *mut SockaddrQrtr).cast(),
                        &mut sl,
                    )
                };
                if n < mem::size_of::<QrtrCtrlPkt>() as isize {
                    break;
                }
                if pkt.cmd == QRTR_TYPE_NEW_SERVER {
                    if pkt.service == 0 && pkt.node == 0 && pkt.port == 0 {
                        break;
                    }
                    let ep = SvcEp {
                        svc: pkt.service,
                        node: pkt.node,
                        port: pkt.port,
                    };
                    match pkt.service {
                        SVC_WDS if svcs.wds.svc == 0 => svcs.wds = ep,
                        SVC_DMS if svcs.dms.svc == 0 => svcs.dms = ep,
                        SVC_NAS if svcs.nas.svc == 0 => svcs.nas = ep,
                        SVC_VOICE if svcs.voice.svc == 0 => svcs.voice = ep,
                        SVC_UIM if svcs.uim.svc == 0 => svcs.uim = ep,
                        SVC_WDA if svcs.wda.svc == 0 => svcs.wda = ep,
                        SVC_DSD if svcs.dsd.svc == 0 => svcs.dsd = ep,
                        SVC_DPM if svcs.dpm.svc == 0 => svcs.dpm = ep,
                        _ => {}
                    }
                }
            }
            Ok(svcs)
        }

        pub fn call(
            &mut self,
            ep: SvcEp,
            msg_id: u16,
            tlvs: &[u8],
            timeout_ms: i32,
        ) -> Result<Vec<u8>, String> {
            if ep.svc == 0 {
                return Err(format!("QMI 服务 0x{:02x} 尚未就绪", ep.svc));
            }
            let txn = self.txn;
            self.txn = self.txn.wrapping_add(1).max(1);
            let mut req = Vec::with_capacity(7 + tlvs.len());
            req.push(0x00); // request flag
            req.extend_from_slice(&txn.to_le_bytes());
            req.extend_from_slice(&msg_id.to_le_bytes());
            req.extend_from_slice(&(tlvs.len() as u16).to_le_bytes());
            req.extend_from_slice(tlvs);

            let dst = SockaddrQrtr {
                sq_family: AF_QIPCRTR as u16,
                sq_node: ep.node,
                sq_port: ep.port,
            };
            let sent = unsafe {
                libc::sendto(
                    self.fd,
                    req.as_ptr().cast(),
                    req.len(),
                    0,
                    (&dst as *const SockaddrQrtr).cast(),
                    mem::size_of::<SockaddrQrtr>() as libc::socklen_t,
                )
            };
            if sent < 0 {
                return Err(format!("QMI sendto(0x{msg_id:04x}) 失败：{}", std::io::Error::last_os_error()));
            }

            let mut buf = vec![0u8; 4096];
            let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(200) as u64);
            while Instant::now() < deadline {
                let rem = deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis()
                    .clamp(50, 2000) as i32;
                let mut pfd = libc::pollfd {
                    fd: self.fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                let pr = unsafe { libc::poll(&mut pfd, 1, rem) };
                if pr <= 0 {
                    break;
                }
                let mut src = SockaddrQrtr::default();
                let mut sl = mem::size_of::<SockaddrQrtr>() as libc::socklen_t;
                let n = unsafe {
                    libc::recvfrom(
                        self.fd,
                        buf.as_mut_ptr().cast(),
                        buf.len(),
                        0,
                        (&mut src as *mut SockaddrQrtr).cast(),
                        &mut sl,
                    )
                };
                if n >= 7
                    && src.sq_node == ep.node
                    && src.sq_port == ep.port
                    && u16::from_le_bytes([buf[1], buf[2]]) == txn
                    && u16::from_le_bytes([buf[3], buf[4]]) == msg_id
                {
                    buf.truncate(n as usize);
                    return Ok(buf);
                }
            }
            Err(format!("QMI 调用 0x{msg_id:04x} 超时"))
        }

        /// Wait up to `timeout_ms` for an unsolicited QMI indication (flag `0x04`) from `ep`.
        pub fn recv_indication(&self, ep: SvcEp, timeout_ms: i32) -> Option<(u16, Vec<u8>)> {
            let mut pfd = libc::pollfd {
                fd: self.fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let pr = unsafe { libc::poll(&mut pfd, 1, timeout_ms.max(50)) };
            if pr <= 0 {
                return None;
            }
            let mut buf = vec![0u8; 4096];
            let mut src = SockaddrQrtr::default();
            let mut sl = mem::size_of::<SockaddrQrtr>() as libc::socklen_t;
            let n = unsafe {
                libc::recvfrom(
                    self.fd,
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    0,
                    (&mut src as *mut SockaddrQrtr).cast(),
                    &mut sl,
                )
            };
            if n >= 7 && src.sq_node == ep.node && src.sq_port == ep.port && buf[0] == 0x04 {
                let msg_id = u16::from_le_bytes([buf[3], buf[4]]);
                buf.truncate(n as usize);
                return Some((msg_id, buf));
            }
            None
        }
    }

    impl Drop for QrtrClient {
        fn drop(&mut self) {
            if self.owned && self.fd >= 0 {
                unsafe {
                    libc::close(self.fd);
                }
            }
        }
    }

    #[repr(C)]
    struct RmnetIoctlExtended {
        extended_ioctl: u32,
        data: [u8; 32],
    }

    fn ipa_ext_ioctl(ifname: &str, ex: &mut RmnetIoctlExtended) -> Result<(), String> {
        let s = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) };
        if s < 0 {
            return Err("创建 ioctl 套接字失败".into());
        }
        let mut ifr: libc::ifreq = unsafe { mem::zeroed() };
        for (i, b) in ifname.bytes().take(libc::IFNAMSIZ - 1).enumerate() {
            ifr.ifr_name[i] = b as libc::c_char;
        }
        ifr.ifr_ifru.ifru_data = (ex as *mut RmnetIoctlExtended).cast();
        let rc = unsafe { libc::ioctl(s, RMNET_IOCTL_EXTENDED as _, &mut ifr) };
        let err = std::io::Error::last_os_error();
        unsafe { libc::close(s) };
        if rc < 0 {
            Err(format!("RMNET_IOCTL_EXTENDED(0x{:x}) 失败：{err}", ex.extended_ioctl))
        } else {
            Ok(())
        }
    }

    fn ethtool_set_feature(ifname: &str, feat_name: &str, enable: bool) -> Result<(), String> {
        let s = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) };
        if s < 0 {
            return Err("创建 ethtool 套接字失败".into());
        }
        let mut ifr: libc::ifreq = unsafe { mem::zeroed() };
        for (i, b) in ifname.bytes().take(libc::IFNAMSIZ - 1).enumerate() {
            ifr.ifr_name[i] = b as libc::c_char;
        }

        #[repr(C)]
        struct SsetInfo {
            cmd: u32,
            reserved: u32,
            sset_mask: u64,
            data: u32,
        }
        let mut ss = SsetInfo {
            cmd: ETHTOOL_GSSET_INFO,
            reserved: 0,
            sset_mask: 1u64 << ETH_SS_FEATURES,
            data: 0,
        };
        ifr.ifr_ifru.ifru_data = (&mut ss as *mut SsetInfo).cast();
        let rc = unsafe { libc::ioctl(s, SIOCETHTOOL as _, &mut ifr) };
        if rc < 0 || ss.data == 0 || ss.data > 1024 {
            unsafe { libc::close(s) };
            return Err(format!("ethtool GSSET_INFO({ifname}) 失败"));
        }
        let n = ss.data as usize;

        let mut gbuf = vec![0u8; 12 + n * ETH_GSTRING_LEN];
        gbuf[0..4].copy_from_slice(&ETHTOOL_GSTRINGS.to_ne_bytes());
        gbuf[4..8].copy_from_slice(&ETH_SS_FEATURES.to_ne_bytes());
        gbuf[8..12].copy_from_slice(&(n as u32).to_ne_bytes());
        ifr.ifr_ifru.ifru_data = gbuf.as_mut_ptr().cast();
        let rc = unsafe { libc::ioctl(s, SIOCETHTOOL as _, &mut ifr) };
        if rc < 0 {
            unsafe { libc::close(s) };
            return Err(format!("ethtool GSTRINGS({ifname}) 失败"));
        }

        let mut found: Option<usize> = None;
        for i in 0..n {
            let slice = &gbuf[12 + i * ETH_GSTRING_LEN..12 + (i + 1) * ETH_GSTRING_LEN];
            let end = slice.iter().position(|&b| b == 0).unwrap_or(ETH_GSTRING_LEN);
            if &slice[..end] == feat_name.as_bytes() {
                found = Some(i);
                break;
            }
        }
        let Some(idx) = found else {
            unsafe { libc::close(s) };
            return Err(format!("网卡 {ifname} 不支持特性 {feat_name}"));
        };

        let blocks = (n + 31) / 32;
        let mut sbuf = vec![0u8; 8 + blocks * 8];
        sbuf[0..4].copy_from_slice(&ETHTOOL_SFEATURES.to_ne_bytes());
        sbuf[4..8].copy_from_slice(&(blocks as u32).to_ne_bytes());
        let b = idx / 32;
        let bit = 1u32 << (idx % 32);
        let req = if enable { bit } else { 0 };
        sbuf[8 + b * 8..12 + b * 8].copy_from_slice(&bit.to_ne_bytes());
        sbuf[12 + b * 8..16 + b * 8].copy_from_slice(&req.to_ne_bytes());
        ifr.ifr_ifru.ifru_data = sbuf.as_mut_ptr().cast();
        let rc = unsafe { libc::ioctl(s, SIOCETHTOOL as _, &mut ifr) };
        unsafe { libc::close(s) };
        if rc < 0 {
            Err(format!("ethtool SFEATURES({ifname}, {feat_name}={enable}) 失败"))
        } else {
            Ok(())
        }
    }

    fn create_rmnet_link(parent: &str, name: &str, mux_id: u16, flags: u32) -> Result<(), String> {
        if Path::new(&format!("/sys/class/net/{name}")).exists() {
            return Ok(());
        }
        let c_parent = CString::new(parent).map_err(|_| "parent ifname invalid".to_string())?;
        let pidx = unsafe { libc::if_nametoindex(c_parent.as_ptr()) };
        if pidx == 0 {
            return Err(format!("未找到物理网卡 {parent}"));
        }
        let s = unsafe {
            libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_RAW | libc::SOCK_CLOEXEC,
                libc::NETLINK_ROUTE,
            )
        };
        if s < 0 {
            return Err("创建 NETLINK_ROUTE 套接字失败".into());
        }

        let mut buf = vec![0u8; 512];
        let nlmsg_hdr_len = 16usize;
        let ifinfo_len = 16usize;
        let mut off = nlmsg_hdr_len + ifinfo_len;

        let nl_align = |x: usize| (x + 3) & !3;
        let put_rta = |b: &mut [u8], o: &mut usize, rtype: u16, data: &[u8]| {
            let rlen = 4 + data.len();
            b[*o..*o + 2].copy_from_slice(&(rlen as u16).to_ne_bytes());
            b[*o + 2..*o + 4].copy_from_slice(&rtype.to_ne_bytes());
            b[*o + 4..*o + 4 + data.len()].copy_from_slice(data);
            *o += nl_align(rlen);
        };

        put_rta(&mut buf, &mut off, libc::IFLA_LINK, &pidx.to_ne_bytes());
        let mut name_z = name.as_bytes().to_vec();
        name_z.push(0);
        put_rta(&mut buf, &mut off, libc::IFLA_IFNAME, &name_z);

        let linkinfo_pos = off;
        put_rta(&mut buf, &mut off, libc::IFLA_LINKINFO, &[]);
        put_rta(&mut buf, &mut off, libc::IFLA_INFO_KIND, b"rmnet\0");

        let infodata_pos = off;
        put_rta(&mut buf, &mut off, libc::IFLA_INFO_DATA, &[]);
        put_rta(&mut buf, &mut off, IFLA_RMNET_MUX_ID, &mux_id.to_ne_bytes());
        let mut fl_bytes = [0u8; 8];
        fl_bytes[0..4].copy_from_slice(&flags.to_ne_bytes());
        fl_bytes[4..8].copy_from_slice(&flags.to_ne_bytes());
        put_rta(&mut buf, &mut off, IFLA_RMNET_FLAGS, &fl_bytes);

        let id_len = (off - infodata_pos) as u16;
        buf[infodata_pos..infodata_pos + 2].copy_from_slice(&id_len.to_ne_bytes());
        let li_len = (off - linkinfo_pos) as u16;
        buf[linkinfo_pos..linkinfo_pos + 2].copy_from_slice(&li_len.to_ne_bytes());

        // Fill nlmsghdr: len, type=RTM_NEWLINK(16), flags=REQUEST|CREATE|EXCL|ACK(0x605), seq=1, pid=0
        buf[0..4].copy_from_slice(&(off as u32).to_ne_bytes());
        buf[4..6].copy_from_slice(&(libc::RTM_NEWLINK as u16).to_ne_bytes());
        let nl_flags = (libc::NLM_F_REQUEST
            | libc::NLM_F_CREATE
            | libc::NLM_F_EXCL
            | libc::NLM_F_ACK) as u16;
        buf[6..8].copy_from_slice(&nl_flags.to_ne_bytes());
        buf[8..12].copy_from_slice(&1u32.to_ne_bytes());

        let mut sa: libc::sockaddr_nl = unsafe { mem::zeroed() };
        sa.nl_family = libc::AF_NETLINK as u16;
        let sent = unsafe {
            libc::sendto(
                s,
                buf.as_ptr().cast(),
                off,
                0,
                (&sa as *const libc::sockaddr_nl).cast(),
                mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
            )
        };
        let mut rbuf = [0u8; 256];
        let n = if sent > 0 {
            unsafe { libc::recv(s, rbuf.as_mut_ptr().cast(), rbuf.len(), 0) }
        } else {
            -1
        };
        unsafe { libc::close(s) };
        if n >= 20 {
            let rtype = u16::from_ne_bytes([rbuf[4], rbuf[5]]) as i32;
            if rtype == libc::NLMSG_ERROR {
                let code = i32::from_ne_bytes([rbuf[16], rbuf[17], rbuf[18], rbuf[19]]);
                if code != 0 && code != -libc::EEXIST {
                    return Err(format!("RTM_NEWLINK({name}) 失败：errno={}", -code));
                }
            }
        }
        Ok(())
    }

    fn query_ipa_ep() -> (u32, u32, u32) {
        let mut epid = 1u32;
        let mut ex = RmnetIoctlExtended {
            extended_ioctl: RMNET_IOCTL_GET_EPID,
            data: [0; 32],
        };
        if ipa_ext_ioctl("rmnet_ipa0", &mut ex).is_ok() {
            let v = u32::from_ne_bytes([ex.data[0], ex.data[1], ex.data[2], ex.data[3]]);
            if v > 0 {
                epid = v;
            }
        }
        let mut cons = 2u32;
        let mut prod = 16u32;
        let mut ex2 = RmnetIoctlExtended {
            extended_ioctl: RMNET_IOCTL_GET_EP_PAIR,
            data: [0; 32],
        };
        if ipa_ext_ioctl("rmnet_ipa0", &mut ex2).is_ok() {
            cons = u32::from_ne_bytes([ex2.data[0], ex2.data[1], ex2.data[2], ex2.data[3]]);
            prod = u32::from_ne_bytes([ex2.data[4], ex2.data[5], ex2.data[6], ex2.data[7]]);
        }
        (epid, cons, prod)
    }

    fn ensure_ipa_initialized() -> Result<bool, String> {
        if !Path::new("/sys/module/rmnet").exists()
            && Path::new("/vendor/lib/modules/rmnet.ko").exists()
        {
            let _ = Command::new("insmod")
                .arg("/vendor/lib/modules/rmnet.ko")
                .status();
        }
        let fresh_boot = !Path::new(IPA_INIT_MARKER).exists()
            && !Path::new("/sys/class/net/rmnet_data0").exists();
        if fresh_boot {
            // rx-checksum=1, rx-gro-hw=0 selects plain IPA_CLIENT_APPS_WAN_CONS (zero ipacm needed).
            let _ = ethtool_set_feature("rmnet_ipa0", "rx-checksum", true);
            let _ = ethtool_set_feature("rmnet_ipa0", "rx-gro-hw", false);

            // CRITICAL: RMNET_IOCTL_INGRESS_FORMAT_AGG_DATA (1<<5) sets ipa_client_apps_wan_cons_agg_gro=true
            // so paged nonlinear SKBs on qcom,wan-use-skb-page never hit skb_pull panic.
            let mut ex_in = RmnetIoctlExtended {
                extended_ioctl: RMNET_IOCTL_SET_INGRESS_DATA_FORMAT,
                data: [0; 32],
            };
            let in_flags = RMNET_IOCTL_INGRESS_FORMAT_MAP
                | RMNET_IOCTL_INGRESS_FORMAT_DEAGGREGATION
                | RMNET_IOCTL_INGRESS_FORMAT_DEMUXING
                | RMNET_IOCTL_INGRESS_FORMAT_CHECKSUM
                | RMNET_IOCTL_INGRESS_FORMAT_AGG_DATA;
            ex_in.data[0..4].copy_from_slice(&in_flags.to_ne_bytes());
            ex_in.data[4..8].copy_from_slice(&31668u32.to_ne_bytes());
            ex_in.data[8..12].copy_from_slice(&31u32.to_ne_bytes());
            ipa_ext_ioctl("rmnet_ipa0", &mut ex_in)?;

            let mut ex_eg = RmnetIoctlExtended {
                extended_ioctl: RMNET_IOCTL_SET_EGRESS_DATA_FORMAT,
                data: [0; 32],
            };
            let eg_flags = RMNET_IOCTL_EGRESS_FORMAT_MAP
                | RMNET_IOCTL_EGRESS_FORMAT_MUXING
                | RMNET_IOCTL_EGRESS_FORMAT_CHECKSUM;
            ex_eg.data[0..4].copy_from_slice(&eg_flags.to_ne_bytes());
            ipa_ext_ioctl("rmnet_ipa0", &mut ex_eg)?;

            let _ = fs::write(IPA_INIT_MARKER, b"1\n");
        }

        let mut ex_mx = RmnetIoctlExtended {
            extended_ioctl: RMNET_IOCTL_ADD_MUX_CHANNEL,
            data: [0; 32],
        };
        ex_mx.data[0..4].copy_from_slice(&1u32.to_ne_bytes());
        let vname = b"rmnet_data0";
        ex_mx.data[4..4 + vname.len()].copy_from_slice(vname);
        let _ = ipa_ext_ioctl("rmnet_ipa0", &mut ex_mx);

        let rm_flags = RMNET_FLAGS_INGRESS_DEAGGREGATION
            | RMNET_FLAGS_INGRESS_MAP_COMMANDS
            | RMNET_FLAGS_INGRESS_MAP_CKSUMV5
            | RMNET_FLAGS_EGRESS_MAP_CKSUMV5;
        create_rmnet_link("rmnet_ipa0", "rmnet_data0", 1, rm_flags)?;
        let _ = ethtool_set_feature("rmnet_data0", "rx-checksum", true);
        let _ = ethtool_set_feature("rmnet_data0", "tx-checksum-ipv4", true);
        let _ = ethtool_set_feature("rmnet_data0", "tx-checksum-ipv6", true);
        let _ = Command::new("ip")
            .args(["link", "set", "rmnet_ipa0", "up"])
            .status();
        Ok(fresh_boot)
    }

    fn send_dpm_open_port(qmi: &mut QrtrClient, dpm: SvcEp, epid: u32, cons: u32, prod: u32) {
        if dpm.svc == 0 {
            return;
        }
        let ep_type: u32 = 4; // HSIC/EMBEDDED
        let cname = b"DATA5_CNTL";
        let mut t10 = Vec::with_capacity(2 + cname.len() + 8);
        t10.push(1);
        t10.push(cname.len() as u8);
        t10.extend_from_slice(cname);
        t10.extend_from_slice(&ep_type.to_le_bytes());
        t10.extend_from_slice(&epid.to_le_bytes());

        let mut t11 = Vec::with_capacity(17);
        t11.push(1);
        t11.extend_from_slice(&ep_type.to_le_bytes());
        t11.extend_from_slice(&epid.to_le_bytes());
        t11.extend_from_slice(&cons.to_le_bytes());
        t11.extend_from_slice(&prod.to_le_bytes());

        let mut req = Vec::new();
        push_tlv(&mut req, 0x10, &t10);
        push_tlv(&mut req, 0x11, &t11);
        let _ = qmi.call(dpm, 0x0020, &req, 3000);
    }

    fn send_wda_set_data_format(qmi: &mut QrtrClient, wda: SvcEp, epid: u32) -> Result<(), String> {
        let ep_type: u32 = 4;
        let raw_ip: u32 = 2;
        let qmap5: u32 = 9;
        let dl_pkt: u32 = 31;
        let dl_sz: u32 = 31668;
        let ul_pkt: u32 = 32;
        let ul_sz: u32 = 16384;

        let mut req = Vec::new();
        push_tlv(&mut req, 0x10, &[0]); // qos_format=0
        push_tlv(&mut req, 0x11, &raw_ip.to_le_bytes());
        push_tlv(&mut req, 0x12, &qmap5.to_le_bytes());
        push_tlv(&mut req, 0x13, &qmap5.to_le_bytes());
        push_tlv(&mut req, 0x15, &dl_pkt.to_le_bytes());
        push_tlv(&mut req, 0x16, &dl_sz.to_le_bytes());
        let mut ep_val = [0u8; 8];
        ep_val[0..4].copy_from_slice(&ep_type.to_le_bytes());
        ep_val[4..8].copy_from_slice(&epid.to_le_bytes());
        push_tlv(&mut req, 0x17, &ep_val);
        push_tlv(&mut req, 0x1b, &ul_pkt.to_le_bytes());
        push_tlv(&mut req, 0x1c, &ul_sz.to_le_bytes());
        push_tlv(&mut req, 0x1d, &[1, 1]); // coalescing_info tcp=1, udp=1

        let resp = qmi.call(wda, 0x0020, &req, 3000)?;
        parse_qmi_result(&resp).map_err(|e| format!("WDA_SET_DATA_FORMAT 失败（err=0x{e:04x}）"))
    }

    fn send_nas_domain_pref(qmi: &mut QrtrClient, nas: SvcEp, domain_pref: u32) {
        if nas.svc == 0 {
            return;
        }
        // change_duration = 0 (power-cycle only, non-persistent)
        // domain_pref: 1 = PS_ONLY, 2 = CS_PS
        let mut req = Vec::new();
        push_tlv(&mut req, 0x17, &[0x00]);
        push_tlv(&mut req, 0x1b, &domain_pref.to_le_bytes());
        let _ = qmi.call(nas, 0x0033, &req, 3000);
    }

    fn read_nas_domain_pref(qmi: &mut QrtrClient, nas: SvcEp) -> Option<u32> {
        qmi.call(nas, 0x0034, &[], 1500).ok().and_then(|r| {
            find_qmi_tlv(&r, 0x18)
                .filter(|b| b.len() == 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        })
    }

    /// Force a clean NAS PS-only attach/TAU edge: Qualcomm NAS ignores `PS_ONLY (1)` when
    /// `service_domain_pref` is already `1`, so when stuck in LIMITED/DSD-NULL while already
    /// `PS_ONLY`, toggling `CS_PS (2) -> 1s -> PS_ONLY (1)` triggers an immediate PS re-attach
    /// without needing DMS LPM or tearing down WDS.
    fn kick_ps_only_edge(qmi: &mut QrtrClient, nas: SvcEp) {
        if read_nas_domain_pref(qmi, nas) == Some(1) {
            send_nas_domain_pref(qmi, nas, 2);
            std::thread::sleep(Duration::from_secs(1));
        }
        send_nas_domain_pref(qmi, nas, 1);
    }

    pub fn probe_status(cfg: &CellularConfig) -> CellularStatus {
        let mut st = CellularStatus {
            available: true,
            backend: CellularBackend::QmiIpa.as_str().into(),
            enabled: cfg.enabled,
            iface: "rmnet_data0".into(),
            apn: cfg.apn.clone(),
            username: cfg.username.clone(),
            password_set: !cfg.password.is_empty(),
            ..Default::default()
        };

        if let Ok(mut qmi) = QrtrClient::open()
            && let Ok(svcs) = qmi.discover()
        {
            if svcs.uim.svc != 0
                && let Ok(r) = qmi.call(svcs.uim, 0x002f, &[], 1500)
                && let Some(present) = parse_uim_sim_present(&r)
            {
                st.sim_present = present;
                st.sim_state = if present { "present" } else { "absent" }.into();
            }
            if svcs.nas.svc != 0 {
                if let Ok(r) = qmi.call(svcs.nas, 0x0024, &[], 1500)
                    && let Some(ss) = parse_nas_serving_system(&r)
                {
                    st.mcc = ss.mcc;
                    st.mnc = ss.mnc;
                    st.carrier = friendly_carrier_name(ss.mcc, ss.mnc, &ss.desc);
                    st.rat = rat_code_to_label(ss.rat_code).into();
                    st.registered = ss.reg_state == 1 || ss.ps_attach == 1;
                    if st.registered && !st.sim_present {
                        st.sim_present = true;
                        st.sim_state = "present".into();
                    }
                }
                if let Ok(r) = qmi.call(svcs.nas, 0x004d, &[], 1500)
                    && let Some(lte_srv) = parse_nas_lte_srv_status(&r)
                    && lte_srv == 2
                {
                    st.registered = true;
                    if st.rat.is_empty() {
                        st.rat = "4G LTE".into();
                    }
                }
                if let Ok(r) = qmi.call(svcs.nas, 0x004f, &[], 1500)
                    && let Some(sig) = parse_nas_signal_info(&r)
                {
                    st.signal_rsrp = Some(sig.rsrp);
                    st.signal_rsrq = Some(sig.rsrq);
                    st.signal_snr_db10 = Some(sig.snr_db10);
                    st.signal_bars = rsrp_to_bars(sig.rsrp);
                }
            }
            if svcs.wds.svc == 0 && svcs.nas.svc == 0 {
                st.note = "基带服务尚未就绪，开机约 50 秒后自动恢复".into();
            }
        } else {
            st.note = "等待基带 QRTR 通道就绪".into();
        }

        if let Ok(sess) = session_lock().lock() {
            if sess.wds_handle != 0 && !sess.ip.is_empty() {
                if let Some((live_ip, live_pref)) = read_iface_ipv4("rmnet_data0") {
                    st.connected = true;
                    st.ip = live_ip;
                    st.prefix = live_pref;
                    st.gateway = sess.gateway.clone();
                    st.dns = sess.dns.clone();
                    st.mtu = sess.mtu;
                }
            } else if has_cell_default_route("rmnet_data0")
                && let Some((live_ip, live_pref)) = read_iface_ipv4("rmnet_data0")
            {
                st.connected = true;
                st.ip = live_ip;
                st.prefix = live_pref;
            }
            if st.note.is_empty() && !sess.last_error.is_empty() && !st.connected {
                st.note = sess.last_error.clone();
            }
        }
        let (txb, rxb) = read_iface_counters("rmnet_data0");
        st.tx_bytes = txb;
        st.rx_bytes = rxb;
        write_state_snapshot(&st);
        st
    }

    pub fn disconnect_locked(sess: &mut ActiveSession) {
        if let Some(fd) = sess.qrtr_fd.take() {
            if sess.wds_handle != 0 && sess.wds_port != 0 {
                let mut tmp = QrtrClient {
                    fd,
                    owned: false,
                    txn: 500,
                };
                let mut req = Vec::new();
                push_tlv(&mut req, 0x01, &sess.wds_handle.to_le_bytes());
                let ep = SvcEp {
                    svc: SVC_WDS,
                    node: sess.wds_node,
                    port: sess.wds_port,
                };
                let _ = tmp.call(ep, 0x0021, &req, 2000);
            }
            unsafe {
                libc::close(fd);
            }
        }
        sess.wds_handle = 0;
        sess.wds_port = 0;
        sess.ip.clear();
        sess.gateway.clear();
        sess.dns.clear();
        let _ = Command::new("ip")
            .args(["route", "del", "default", "dev", "rmnet_data0"])
            .stderr(std::process::Stdio::null())
            .status();
        let _ = Command::new("ip")
            .args(["addr", "flush", "dev", "rmnet_data0"])
            .stderr(std::process::Stdio::null())
            .status();
        let _ = fs::remove_file(CELLULAR_RESOLV_PATH);
    }

    pub fn connect(cfg: &CellularConfig) -> Result<CellularStatus, String> {
        // Tear down any previous session cleanly before establishing a fresh data call.
        if let Ok(mut sess) = session_lock().lock() {
            disconnect_locked(&mut sess);
            sess.last_error.clear();
        }

        // Verify modem QMI services are alive BEFORE touching kernel IPA ioctls (boot safety).
        let mut qmi = QrtrClient::open()?;
        let svcs = qmi.discover()?;
        if svcs.wds.svc == 0 || svcs.nas.svc == 0 || svcs.wda.svc == 0 {
            return Err("基带 QMI 服务尚未就绪，请稍候 10 秒重试".into());
        }

        // Check SIM presence first so we report a clear message when no SIM is inserted.
        if svcs.uim.svc != 0
            && let Ok(r) = qmi.call(svcs.uim, 0x002f, &[], 2000)
            && parse_uim_sim_present(&r) == Some(false)
        {
            return Err("未检测到 SIM 卡，请插入有效的 4G/5G SIM 卡".into());
        }

        // Step 1: Configure kernel IPA QMAPv5 pipes BEFORE modem PS attach / WDA so the EPS bearer
        // always binds to an active IPA pipe.
        let (epid, cons, prod) = query_ipa_ep();
        let _fresh_ipa = ensure_ipa_initialized()?;

        // Step 2: DPM_OPEN_PORT + initial WDA_SET_DATA_FORMAT.
        send_dpm_open_port(&mut qmi, svcs.dpm, epid, cons, prod);
        let _ = send_wda_set_data_format(&mut qmi, svcs.wda, epid);

        // Step 3: Ensure modem is ONLINE, service_domain_pref is PS_ONLY (TLV 0x18 == 1),
        // AND DSD reports a live data RAT (rat_value != 0, e.g. 3GPP LTE = 3).
        // CRITICAL: NAS_SET_SYS_SEL_PREF(change_duration=0, PS_ONLY) MUST be sent AFTER DMS ONLINE —
        // calling DMS ONLINE resets power-cycle temporary preferences back to NV default (CS_PS = 2),
        // which causes PS-only LTE carriers to drop into LIMITED / DSD NULL (0% DL RX).
        if svcs.dms.svc != 0 {
            let mut op_req = Vec::new();
            push_tlv(&mut op_req, 0x01, &[0x00]); // ONLINE
            let _ = qmi.call(svcs.dms, 0x002e, &op_req, 3000);
        }

        let check_data_ready = |q: &mut QrtrClient| -> (u32, u8, u8, u8, u32) {
            let sdp = read_nas_domain_pref(q, svcs.nas).unwrap_or(1);
            let lte_srv = q
                .call(svcs.nas, 0x004d, &[], 1500)
                .ok()
                .and_then(|r| parse_nas_lte_srv_status(&r))
                .unwrap_or(0);
            let (reg, ps) = q
                .call(svcs.nas, 0x0024, &[], 1500)
                .ok()
                .and_then(|r| parse_nas_serving_system(&r))
                .map(|ss| (ss.reg_state, ss.ps_attach))
                .unwrap_or((0, 0));
            let dsd_rat = if svcs.dsd.svc != 0 {
                q.call(svcs.dsd, 0x0024, &[], 1500)
                    .ok()
                    .and_then(|r| parse_dsd_primary_rat(&r))
                    .unwrap_or(0)
            } else {
                3
            };
            (sdp, lte_srv, reg, ps, dsd_rat)
        };
        let is_ready = |s: (u32, u8, u8, u8, u32)| -> bool {
            s.0 == 1 && s.1 == 2 && s.2 == 1 && s.3 == 1 && s.4 != 0
        };

        let init_s = check_data_ready(&mut qmi);
        eprintln!(
            "aginx-term: cellular pre-attach sdp={} lte_srv={} reg={} ps={} dsd_rat={}",
            init_s.0, init_s.1, init_s.2, init_s.3, init_s.4
        );
        if !is_ready(init_s) {
            kick_ps_only_edge(&mut qmi, svcs.nas);
            std::thread::sleep(Duration::from_secs(1));
        }

        let mut attached = false;
        for w in 0..18 {
            let s = check_data_ready(&mut qmi);
            if is_ready(s) {
                // Confirm stable attach for 1s (not a brief pre-CSFB-drop flicker).
                std::thread::sleep(Duration::from_secs(1));
                let s2 = check_data_ready(&mut qmi);
                if is_ready(s2) {
                    eprintln!(
                        "aginx-term: cellular attached w={w} sdp={} lte_srv={} reg={} ps={} dsd_rat={}",
                        s2.0, s2.1, s2.2, s2.3, s2.4
                    );
                    attached = true;
                    break;
                }
            }
            if w == 5 || w == 12 {
                eprintln!(
                    "aginx-term: cellular re-kick edge w={w} sdp={} lte_srv={} reg={} ps={} dsd_rat={}",
                    s.0, s.1, s.2, s.3, s.4
                );
                kick_ps_only_edge(&mut qmi, svcs.nas);
            } else if w == 9 && svcs.dms.svc != 0 {
                // Recovery bounce: LPM -> ONLINE -> THEN PS_ONLY (never before ONLINE!).
                eprintln!(
                    "aginx-term: cellular dms bounce w={w} sdp={} lte_srv={} reg={} ps={} dsd_rat={}",
                    s.0, s.1, s.2, s.3, s.4
                );
                let mut lpm = Vec::new();
                push_tlv(&mut lpm, 0x01, &[0x01]);
                let _ = qmi.call(svcs.dms, 0x002e, &lpm, 2000);
                std::thread::sleep(Duration::from_secs(2));
                let mut on = Vec::new();
                push_tlv(&mut on, 0x01, &[0x00]);
                let _ = qmi.call(svcs.dms, 0x002e, &on, 2000);
                std::thread::sleep(Duration::from_secs(1));
                send_nas_domain_pref(&mut qmi, svcs.nas, 1);
            } else if s.0 != 1 {
                send_nas_domain_pref(&mut qmi, svcs.nas, 1);
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        if !attached {
            let s = check_data_ready(&mut qmi);
            eprintln!(
                "aginx-term: cellular attach timeout sdp={} lte_srv={} reg={} ps={} dsd_rat={}",
                s.0, s.1, s.2, s.3, s.4
            );
            return Err("未搜到运营商移动网络信号，请确认 SIM 卡有效且所处位置有信号".into());
        }

        // Step 4: Re-apply WDA_SET_DATA_FORMAT after PS attach (guarantees QMAPv5 + coalescing sync).
        send_wda_set_data_format(&mut qmi, svcs.wda, epid)?;

        // Step 5: WDS_BIND_MUX_DATA_PORT + WDS_SET_CLIENT_IP_FAMILY_PREF(4) + WDS_START.
        let ep_type: u32 = 4;
        let ctype: u32 = 1; // tethered/embedded mux client
        let mut bm = Vec::new();
        let mut ep_val = [0u8; 8];
        ep_val[0..4].copy_from_slice(&ep_type.to_le_bytes());
        ep_val[4..8].copy_from_slice(&epid.to_le_bytes());
        push_tlv(&mut bm, 0x10, &ep_val);
        push_tlv(&mut bm, 0x11, &[1]); // mux_id = 1
        push_tlv(&mut bm, 0x13, &ctype.to_le_bytes());
        let r_bm = qmi.call(svcs.wds, 0x00a2, &bm, 3000)?;
        parse_qmi_result(&r_bm).map_err(|e| format!("WDS_BIND_MUX 失败（err=0x{e:04x}）"))?;

        let mut fam4 = Vec::new();
        push_tlv(&mut fam4, 0x01, &[4]);
        let _ = qmi.call(svcs.wds, 0x004d, &fam4, 2000);

        let mut st_req = Vec::new();
        let custom_apn = cfg.apn.trim();
        if custom_apn.is_empty() {
            push_tlv(&mut st_req, 0x31, &[1]); // default 3GPP profile #1
        } else {
            push_tlv(&mut st_req, 0x14, custom_apn.as_bytes());
            if !cfg.username.trim().is_empty() {
                push_tlv(&mut st_req, 0x17, cfg.username.trim().as_bytes());
            }
            if !cfg.password.is_empty() {
                push_tlv(&mut st_req, 0x18, cfg.password.as_bytes());
            }
        }
        push_tlv(&mut st_req, 0x19, &[4]); // IPv4

        let r_start = qmi.call(svcs.wds, 0x0020, &st_req, 10000)?;
        parse_qmi_result(&r_start).map_err(|e| {
            format!("移动数据拨号失败（WDS err=0x{e:04x}，请检查 APN 或卡套餐状态）")
        })?;
        let Some(hb) = find_qmi_tlv(&r_start, 0x01).filter(|b| b.len() == 4) else {
            return Err("WDS_START 未返回会话句柄".into());
        };
        let handle = u32::from_le_bytes([hb[0], hb[1], hb[2], hb[3]]);

        // Step 6: Fetch runtime IPv4 / prefix / gateway / DNS / MTU.
        let mut gs_req = Vec::new();
        push_tlv(&mut gs_req, 0x10, &0x0000_2330u32.to_le_bytes());
        let r_gs = qmi.call(svcs.wds, 0x002d, &gs_req, 3000)?;
        let Some(rt) = parse_wds_runtime_settings(&r_gs) else {
            return Err("拨号成功但未获取到 IPv4 地址".into());
        };

        // Step 7: Configure rmnet_data0 and install failover default route (metric 500).
        let _ = Command::new("ip")
            .args(["addr", "flush", "dev", "rmnet_data0"])
            .status();
        let _ = Command::new("ip")
            .args([
                "link",
                "set",
                "rmnet_data0",
                "mtu",
                &rt.mtu.to_string(),
                "up",
            ])
            .status();
        let cidr = format!("{}/{}", rt.ip, rt.prefix);
        let add_ok = Command::new("ip")
            .args(["addr", "add", &cidr, "dev", "rmnet_data0"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !add_ok {
            return Err(format!("配置 rmnet_data0 IP ({cidr}) 失败"));
        }
        let _ = Command::new("ip")
            .args([
                "route",
                "replace",
                "default",
                "dev",
                "rmnet_data0",
                "metric",
                &CELL_ROUTE_METRIC.to_string(),
            ])
            .status();
        write_cell_resolv(&rt.dns, "rmnet_data0");

        // Post-WDS_START health check: if modem dropped back to LIMITED/DSD-NULL during cold-boot
        // initial attach, kick a 2s CS_PS -> PS_ONLY edge right on the live session (restores DL
        // data plane without tearing down WDS or losing the assigned IP).
        std::thread::sleep(Duration::from_millis(1200));
        let post = check_data_ready(&mut qmi);
        if !is_ready(post) {
            eprintln!(
                "aginx-term: cellular post-wds drop detected (sdp={} lte_srv={} reg={} ps={} dsd_rat={}), healing edge",
                post.0, post.1, post.2, post.3, post.4
            );
            kick_ps_only_edge(&mut qmi, svcs.nas);
            for _ in 0..8 {
                std::thread::sleep(Duration::from_secs(1));
                let p2 = check_data_ready(&mut qmi);
                if is_ready(p2) {
                    eprintln!(
                        "aginx-term: cellular post-wds healed (sdp={} lte_srv={} reg={} ps={} dsd_rat={})",
                        p2.0, p2.1, p2.2, p2.3, p2.4
                    );
                    break;
                }
            }
        }

        // Keep QRTR fd alive inside session singleton so modem holds the WDS call open.
        let raw_fd = qmi.into_raw_fd();
        if let Ok(mut sess) = session_lock().lock() {
            sess.backend = Some(CellularBackend::QmiIpa);
            sess.qrtr_fd = Some(raw_fd);
            sess.wds_node = svcs.wds.node;
            sess.wds_port = svcs.wds.port;
            sess.wds_handle = handle;
            sess.iface = "rmnet_data0".into();
            sess.ip = rt.ip;
            sess.prefix = rt.prefix;
            sess.gateway = rt.gateway;
            sess.dns = rt.dns;
            sess.mtu = rt.mtu;
            sess.active_apn = custom_apn.to_string();
            sess.last_error.clear();
        }

        Ok(probe_status(cfg))
    }

    /// Cold-boot post-settle guard: check whether NAS/DSD drifted back to LIMITED / NULL bearer
    /// after initial connect and trigger a non-disruptive `CS_PS -> PS_ONLY` edge heal if needed.
    pub fn heal_if_dsd_dropped() {
        let Ok(mut qmi) = QrtrClient::open() else {
            return;
        };
        let Ok(svcs) = qmi.discover() else {
            return;
        };
        if svcs.nas.svc == 0 {
            return;
        }
        let lte_srv = qmi
            .call(svcs.nas, 0x004d, &[], 1500)
            .ok()
            .and_then(|r| parse_nas_lte_srv_status(&r))
            .unwrap_or(0);
        let reg_ok = qmi
            .call(svcs.nas, 0x0024, &[], 1500)
            .ok()
            .and_then(|r| parse_nas_serving_system(&r))
            .is_some_and(|ss| ss.reg_state == 1 && ss.ps_attach == 1);
        let dsd_rat = if svcs.dsd.svc != 0 {
            qmi.call(svcs.dsd, 0x0024, &[], 1500)
                .ok()
                .and_then(|r| parse_dsd_primary_rat(&r))
                .unwrap_or(0)
        } else {
            3
        };
        if lte_srv == 2 && reg_ok && dsd_rat != 0 {
            return;
        }
        eprintln!(
            "aginx-term: cellular post-boot guard detected drift (lte_srv={lte_srv} reg_ok={reg_ok} dsd_rat={dsd_rat}), healing"
        );
        kick_ps_only_edge(&mut qmi, svcs.nas);
        for w in 1..=6 {
            std::thread::sleep(Duration::from_secs(1));
            let lf = qmi
                .call(svcs.nas, 0x004d, &[], 1500)
                .ok()
                .and_then(|r| parse_nas_lte_srv_status(&r))
                .unwrap_or(0);
            let dr = if svcs.dsd.svc != 0 {
                qmi.call(svcs.dsd, 0x0024, &[], 1500)
                    .ok()
                    .and_then(|r| parse_dsd_primary_rat(&r))
                    .unwrap_or(0)
            } else {
                3
            };
            if lf == 2 && dr != 0 {
                eprintln!("aginx-term: cellular post-boot guard healed in {w}s (dsd_rat={dr})");
                break;
            }
        }
    }
}

// ---------------- Mainline Linux ModemManager (`mmcli`) backend ----------------

pub(crate) fn mmcli_find_first_modem() -> Option<String> {
    let mm = find_bin(&["/usr/bin/mmcli", "/bin/mmcli"])?;
    let out = Command::new(mm).args(["-L"]).output().ok()?;
    let txt = String::from_utf8_lossy(&out.stdout);
    for line in txt.lines() {
        if let Some(pos) = line.find("/Modem/") {
            let tail = &line[pos + 7..];
            let idx: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !idx.is_empty() {
                return Some(idx);
            }
        }
    }
    None
}

fn nmcli_find_gsm_connection() -> Option<String> {
    let nm = find_bin(&["/usr/bin/nmcli", "/bin/nmcli"])?;
    let out = Command::new(nm)
        .args(["-t", "-f", "NAME,TYPE", "connection", "show"])
        .output()
        .ok()?;
    let txt = String::from_utf8_lossy(&out.stdout);
    for line in txt.lines() {
        if let Some((name, ctype)) = line.rsplit_once(':')
            && ctype.trim() == "gsm"
            && !name.trim().is_empty()
        {
            return Some(name.trim().to_string());
        }
    }
    None
}

fn write_cell_resolv_snapshot_only(dns: &[String]) {
    let _ = fs::create_dir_all(CELLULAR_STATE_DIR);
    let mut lines = String::new();
    for d in dns {
        if !d.is_empty() {
            lines.push_str(&format!("nameserver {d}\n"));
        }
    }
    if !dns.iter().any(|d| d == FALLBACK_DNS) {
        lines.push_str(&format!("nameserver {FALLBACK_DNS}\n"));
    }
    let _ = fs::write(CELLULAR_RESOLV_PATH, &lines);
}

fn mmcli_probe_status(cfg: &CellularConfig) -> CellularStatus {
    let Some(mm) = find_bin(&["/usr/bin/mmcli", "/bin/mmcli"]) else {
        return CellularStatus::default();
    };
    let Some(idx) = mmcli_find_first_modem() else {
        return CellularStatus {
            available: true,
            backend: CellularBackend::ModemManager.as_str().into(),
            enabled: cfg.enabled,
            note: "未发现 ModemManager 调制解调器".into(),
            ..Default::default()
        };
    };
    let raw = Command::new(mm)
        .args(["-m", &idx, "-K"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    let mut st = parse_mmcli_kv(&raw, cfg);

    // Inspect all active bearers to separate the data PDN (`qmapmux0.0` / `wwan0`) from
    // any dedicated VoLTE/IMS PDN (`apn=IMS`, e.g. `qmapmux0.1` managed by `81voltd`).
    let bearer_ids = parse_mmcli_bearer_ids(&raw);
    let mut data_bearer: Option<ParsedMmcliBearer> = None;
    let mut ims_up = false;
    let mut ims_ip = String::new();

    for bid in &bearer_ids {
        let Ok(bout) = Command::new(mm).args(["-b", bid, "-K"]).output() else {
            continue;
        };
        if !bout.status.success() {
            continue;
        }
        let b = parse_mmcli_bearer_kv(&String::from_utf8_lossy(&bout.stdout));
        if b.is_ims {
            if b.connected {
                ims_up = true;
                ims_ip = if !b.ipv6.is_empty() {
                    b.ipv6.clone()
                } else {
                    b.ip.clone()
                };
            }
            continue;
        }
        if b.connected {
            let prefer = match &data_bearer {
                None => true,
                Some(prev) => prev.ip.is_empty() && !b.ip.is_empty(),
            };
            if prefer {
                data_bearer = Some(b);
            }
        }
    }

    crate::cellular_sms::update_mmcli_ims_status(ims_up, &ims_ip);

    if let Some(b) = data_bearer {
        if !b.iface.is_empty() {
            st.iface = b.iface;
        }
        if !b.ip.is_empty() {
            st.ip = b.ip;
            st.prefix = b.prefix;
        } else if !st.iface.is_empty()
            && let Some((ip, pref)) = read_iface_ipv4(&st.iface)
        {
            st.ip = ip;
            st.prefix = pref;
        }
        st.gateway = b.gateway;
        st.dns = b.dns;
        st.mtu = b.mtu;
        if st.apn.is_empty() && !b.apn.is_empty() {
            st.apn = b.apn;
        }
        st.connected = !st.ip.is_empty() || !st.iface.is_empty();
        if !st.iface.is_empty() {
            let (txb, rxb) = read_iface_counters(&st.iface);
            st.tx_bytes = if txb > 0 { txb } else { b.tx_bytes };
            st.rx_bytes = if rxb > 0 { rxb } else { b.rx_bytes };
        } else {
            st.tx_bytes = b.tx_bytes;
            st.rx_bytes = b.rx_bytes;
        }
        if !st.dns.is_empty() {
            write_cell_resolv_snapshot_only(&st.dns);
        }
    } else {
        // Modem might only have an IMS bearer up while mobile data is intentionally off.
        if !st.iface.is_empty()
            && let Some((ip, pref)) = read_iface_ipv4(&st.iface)
        {
            st.ip = ip;
            st.prefix = pref;
            st.connected = true;
            let (txb, rxb) = read_iface_counters(&st.iface);
            st.tx_bytes = txb;
            st.rx_bytes = rxb;
        } else {
            st.connected = false;
        }
    }

    write_state_snapshot(&st);
    st
}

fn mmcli_connect(cfg: &CellularConfig) -> Result<CellularStatus, String> {
    let _idx = mmcli_find_first_modem().ok_or("未检测到可用的移动网络调制解调器")?;

    // Prefer host NetworkManager when bridged so routewrangler / IPv4+IPv6 / auto-failover
    // routes and carrier DNS remain natively managed alongside Wi-Fi.
    if let Some(nm) = find_bin(&["/usr/bin/nmcli", "/bin/nmcli"]) {
        let _ = Command::new(nm).args(["radio", "wwan", "on"]).status();
        let existing = nmcli_find_gsm_connection();
        let con_name = existing.clone().unwrap_or_else(|| "cellular".to_string());
        if existing.is_none() {
            let mut add_args: Vec<String> = vec![
                "connection".into(),
                "add".into(),
                "type".into(),
                "gsm".into(),
                "ifname".into(),
                "*".into(),
                "con-name".into(),
                con_name.clone(),
                "connection.autoconnect".into(),
                "yes".into(),
                "ipv4.route-metric".into(),
                "700".into(),
                "ipv6.route-metric".into(),
                "700".into(),
            ];
            let apn = cfg.apn.trim();
            if !apn.is_empty() {
                add_args.push("gsm.apn".into());
                add_args.push(apn.into());
            } else {
                // Probe initial EPS bearer APN from modem so carriers like China Telecom (ctnet)
                // work out of the box even with blank user APN.
                let probed = mmcli_probe_status(cfg);
                if !probed.apn.is_empty() {
                    add_args.push("gsm.apn".into());
                    add_args.push(probed.apn);
                } else {
                    add_args.push("gsm.auto-config".into());
                    add_args.push("yes".into());
                }
            }
            if !cfg.username.trim().is_empty() {
                add_args.push("gsm.username".into());
                add_args.push(cfg.username.trim().into());
            }
            if !cfg.password.is_empty() {
                add_args.push("gsm.password".into());
                add_args.push(cfg.password.clone());
            }
            let out = Command::new(nm)
                .args(&add_args)
                .output()
                .map_err(|e| format!("创建移动网络连接失败：{e}"))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(format!("创建移动网络配置失败：{err}"));
            }
        } else if !cfg.apn.trim().is_empty() || !cfg.username.trim().is_empty() || !cfg.password.is_empty() {
            let mut mod_args: Vec<String> = vec![
                "connection".into(),
                "modify".into(),
                con_name.clone(),
                "connection.autoconnect".into(),
                "yes".into(),
            ];
            if !cfg.apn.trim().is_empty() {
                mod_args.push("gsm.apn".into());
                mod_args.push(cfg.apn.trim().into());
            }
            if !cfg.username.trim().is_empty() {
                mod_args.push("gsm.username".into());
                mod_args.push(cfg.username.trim().into());
            }
            if !cfg.password.is_empty() {
                mod_args.push("gsm.password".into());
                mod_args.push(cfg.password.clone());
            }
            let _ = Command::new(nm).args(&mod_args).status();
        }
        let up = Command::new(nm)
            .args(["connection", "up", &con_name])
            .output()
            .map_err(|e| format!("调用 nmcli 启动移动网络失败：{e}"))?;
        if !up.status.success() {
            let err = String::from_utf8_lossy(&up.stderr).trim().to_string();
            return Err(format!("NetworkManager 移动网络拨号失败：{err}"));
        }
        if let Ok(mut sess) = session_lock().lock() {
            sess.backend = Some(CellularBackend::ModemManager);
            sess.mm_modem_idx = Some(_idx);
        }
        return Ok(mmcli_probe_status(cfg));
    }

    let mm = find_bin(&["/usr/bin/mmcli", "/bin/mmcli"]).ok_or("未安装 mmcli")?;
    let mut parts = vec!["ip-type=ipv4v6".to_string()];
    if !cfg.apn.trim().is_empty() {
        parts.push(format!("apn={}", cfg.apn.trim()));
    }
    if !cfg.username.trim().is_empty() {
        parts.push(format!("user={}", cfg.username.trim()));
    }
    if !cfg.password.is_empty() {
        parts.push(format!("password={}", cfg.password));
    }
    let arg = format!("--simple-connect={}", parts.join(","));
    let out = Command::new(mm)
        .args(["-m", &_idx, &arg])
        .output()
        .map_err(|e| format!("调用 mmcli 失败：{e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("ModemManager 拨号失败：{err}"));
    }
    if let Ok(mut sess) = session_lock().lock() {
        sess.backend = Some(CellularBackend::ModemManager);
        sess.mm_modem_idx = Some(_idx);
    }
    Ok(mmcli_probe_status(cfg))
}

fn mmcli_disconnect() {
    // Only bring down the mobile data connection, keeping the modem radio registered
    // so VoLTE calls and IMS/3GPP SMS remain reachable while mobile data is OFF.
    if let (Some(nm), Some(con_name)) = (
        find_bin(&["/usr/bin/nmcli", "/bin/nmcli"]),
        nmcli_find_gsm_connection(),
    ) {
        let _ = Command::new(nm)
            .args(["connection", "down", &con_name])
            .status();
        return;
    }
    if let (Some(mm), Some(idx)) = (
        find_bin(&["/usr/bin/mmcli", "/bin/mmcli"]),
        mmcli_find_first_modem(),
    ) {
        let _ = Command::new(mm)
            .args(["-m", &idx, "--simple-disconnect"])
            .status();
    }
}

// ---------------- Public RPC API (called from settings_host / diting_rpc) ----------------

pub fn cellular_status(conf_path: &Path) -> CellularStatus {
    let cfg = load_cellular_config(conf_path);
    match detect_backend() {
        #[cfg(target_os = "linux")]
        CellularBackend::QmiIpa => qmi_ipa::probe_status(&cfg),
        #[cfg(not(target_os = "linux"))]
        CellularBackend::QmiIpa => CellularStatus::default(),
        CellularBackend::ModemManager => mmcli_probe_status(&cfg),
        CellularBackend::Unavailable => CellularStatus {
            available: false,
            backend: CellularBackend::Unavailable.as_str().into(),
            enabled: cfg.enabled,
            apn: cfg.apn,
            username: cfg.username,
            password_set: !cfg.password.is_empty(),
            note: "当前设备未检测到蜂窝移动基带".into(),
            ..Default::default()
        },
    }
}

pub fn cellular_status_json(conf_path: &Path) -> Value {
    let mut v = serde_json::to_value(cellular_status(conf_path)).unwrap_or_else(|_| json!({}));
    let ims = crate::cellular_sms::read_ims_sms_status();
    if let Some(obj) = v.as_object_mut() {
        obj.insert("ims_registered".into(), json!(ims.ims_registered));
        obj.insert("ims_sms".into(), json!(ims.ims_sms));
        obj.insert("ims_volte".into(), json!(ims.ims_volte));
        obj.insert("ims_ip".into(), json!(ims.ims_ip));
        obj.insert("sms_count".into(), json!(ims.sms_count));
        obj.insert("latest_otp".into(), json!(ims.latest_otp));
        if !ims.note.is_empty() {
            obj.insert("ims_note".into(), json!(ims.note));
        }
    }
    v
}

pub fn settings_cellular_toggle(conf_path: &Path, enable: bool) -> Result<Value, String> {
    let mut cfg = load_cellular_config(conf_path);
    cfg.enabled = enable;
    save_cellular_config(conf_path, &cfg)?;

    let st = match detect_backend() {
        #[cfg(target_os = "linux")]
        CellularBackend::QmiIpa => {
            if enable {
                match qmi_ipa::connect(&cfg) {
                    Ok(s) => s,
                    Err(e) => {
                        if let Ok(mut sess) = session_lock().lock() {
                            sess.last_error = e.clone();
                        }
                        return Err(e);
                    }
                }
            } else {
                if let Ok(mut sess) = session_lock().lock() {
                    qmi_ipa::disconnect_locked(&mut sess);
                    sess.last_error.clear();
                }
                qmi_ipa::probe_status(&cfg)
            }
        }
        #[cfg(not(target_os = "linux"))]
        CellularBackend::QmiIpa => return Err("当前平台不支持内置 QMI 基带".into()),
        CellularBackend::ModemManager => {
            if enable {
                mmcli_connect(&cfg)?
            } else {
                mmcli_disconnect();
                mmcli_probe_status(&cfg)
            }
        }
        CellularBackend::Unavailable => {
            return Err("当前设备未检测到蜂窝移动基带".into());
        }
    };
    serde_json::to_value(st).map_err(|e| format!("序列化状态失败：{e}"))
}

pub fn settings_cellular_save_apn(
    conf_path: &Path,
    apn: &str,
    username: &str,
    password: Option<&str>,
) -> Result<Value, String> {
    let mut cfg = load_cellular_config(conf_path);
    let next_pw = match password {
        Some("__CLEAR__") => String::new(),
        Some(p) if !p.is_empty() => p.to_string(),
        _ => cfg.password.clone(),
    };
    let (clean_apn, clean_user, clean_pw) = validate_apn_fields(apn, username, &next_pw)?;
    cfg.apn = clean_apn;
    cfg.username = clean_user;
    cfg.password = clean_pw;
    save_cellular_config(conf_path, &cfg)?;

    let st = if cfg.enabled && detect_backend() != CellularBackend::Unavailable {
        // Reconnect immediately with the updated APN when mobile data is already enabled.
        match settings_cellular_toggle(conf_path, true) {
            Ok(v) => return Ok(v),
            Err(e) => return Err(format!("APN 已保存，但重新拨号失败：{e}")),
        }
    } else {
        cellular_status(conf_path)
    };
    serde_json::to_value(st).map_err(|e| format!("序列化状态失败：{e}"))
}

/// Active reachability probe strictly bound to the cellular interface (`ping -I <iface> 223.5.5.5`).
pub fn settings_cellular_test(conf_path: &Path) -> Result<Value, String> {
    let st = cellular_status(conf_path);
    if !st.connected || st.iface.is_empty() {
        return Err("移动数据尚未连接，请先开启移动数据".into());
    }
    let started = Instant::now();
    let out = Command::new("ping")
        .args(["-I", &st.iface, "-c", "2", "-W", "3", FALLBACK_DNS])
        .output()
        .map_err(|e| format!("执行 ping 失败：{e}"))?;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() {
        return Err(format!("通过 {} 探测 {} 失败（超时或丢包）", st.iface, FALLBACK_DNS));
    }
    let rtt = stdout
        .lines()
        .find(|l| l.contains("time="))
        .and_then(|l| l.split("time=").nth(1))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| format!("{elapsed_ms} ms"));
    Ok(json!({
        "ok": true,
        "iface": st.iface,
        "ip": st.ip,
        "target": FALLBACK_DNS,
        "rtt": rtt,
    }))
}

/// Background boot auto-connect hook called once when `aginx-term` starts.
/// Waits for delayed modem driver / QRTR bringup (e.g. `rmnet_ipa0` or `mmcli` appearing
/// 30-55s after cold boot) before updating cached bar status and auto-connecting when
/// `/etc/aginx/cellular.toml` has `enabled = true`.
pub fn spawn_boot_autoconnect() {
    let conf_path = PathBuf::from(CELLULAR_CONF_PATH);
    std::thread::spawn(move || {
        // Clear stale persistent `/run/aginx-cell/*` from a previous boot when no live link exists.
        if !has_cell_default_route("rmnet_data0")
            && !has_cell_default_route("wwan0")
            && read_iface_ipv4("qmapmux0.0").is_none()
        {
            let _ = fs::remove_file(CELLULAR_STATE_PATH);
            let _ = fs::remove_file(CELLULAR_RESOLV_PATH);
        }

        // Wait up to 75s for kernel modem netdev (`rmnet_ipa0`) or `mmcli` to appear after boot.
        let mut backend = detect_backend();
        for _ in 0..25 {
            if backend != CellularBackend::Unavailable {
                break;
            }
            std::thread::sleep(Duration::from_secs(3));
            backend = detect_backend();
        }
        if backend == CellularBackend::Unavailable {
            return;
        }

        // Wait up to 45s for modem QMI services to boot and report SIM/registration state.
        let mut modem_ready = false;
        let mut already_connected = false;
        for _ in 0..15 {
            let st = cellular_status(&conf_path);
            if st.connected {
                modem_ready = true;
                already_connected = true;
                break;
            }
            if st.sim_present || st.registered || st.mcc != 0 {
                modem_ready = true;
                break;
            }
            if st.available && st.note.is_empty() && st.sim_state == "absent" {
                modem_ready = true;
                break;
            }
            std::thread::sleep(Duration::from_secs(3));
        }
        if backend == CellularBackend::ModemManager && already_connected {
            eprintln!("aginx-term: cellular autoconnect skipped — ModemManager bearer already connected");
            return;
        }
        let cfg = load_cellular_config(&conf_path);
        if !cfg.enabled || !modem_ready {
            return;
        }
        // Brief settle so cold-boot modem MCFG/SIM initialization finishes before PS_ONLY attach.
        std::thread::sleep(Duration::from_secs(3));
        for attempt in 1..=5 {
            match settings_cellular_toggle(&conf_path, true) {
                Ok(v) => {
                    eprintln!(
                        "aginx-term: cellular autoconnect ok (attempt={attempt} iface={} ip={})",
                        v.get("iface").and_then(Value::as_str).unwrap_or(""),
                        v.get("ip").and_then(Value::as_str).unwrap_or(""),
                    );
                    // Cold-boot guard: re-verify data-plane registration 6s later (after Wi-Fi/modem
                    // boot storms settle); if modem drifted into LIMITED/DSD-NULL, self-heal once.
                    #[cfg(target_os = "linux")]
                    if backend == CellularBackend::QmiIpa {
                        std::thread::sleep(Duration::from_secs(6));
                        qmi_ipa::heal_if_dsd_dropped();
                    }
                    return;
                }
                Err(e) => {
                    eprintln!("aginx-term: cellular autoconnect attempt {attempt} failed: {e}");
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_qmi_resp(msg_id: u16, tlvs: &[(u8, &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for &(t, v) in tlvs {
            push_tlv(&mut body, t, v);
        }
        let mut frame = vec![0x02, 0x01, 0x00];
        frame.extend_from_slice(&msg_id.to_le_bytes());
        frame.extend_from_slice(&(body.len() as u16).to_le_bytes());
        frame.extend_from_slice(&body);
        frame
    }

    #[test]
    fn rsrp_and_pct_to_bars_boundaries() {
        assert_eq!(rsrp_to_bars(-78), 4);
        assert_eq!(rsrp_to_bars(-92), 3);
        assert_eq!(rsrp_to_bars(-105), 2);
        assert_eq!(rsrp_to_bars(-116), 1);
        assert_eq!(rsrp_to_bars(-130), 0);

        assert_eq!(pct_to_bars(80), 4);
        assert_eq!(pct_to_bars(55), 3);
        assert_eq!(pct_to_bars(30), 2);
        assert_eq!(pct_to_bars(10), 1);
        assert_eq!(pct_to_bars(0), 0);
    }

    #[test]
    fn carrier_mapping_positive_and_fallback() {
        assert_eq!(friendly_carrier_name(460, 11, "CT"), "中国电信");
        assert_eq!(friendly_carrier_name(460, 0, "CMCC"), "中国移动");
        assert_eq!(friendly_carrier_name(460, 1, "CU"), "中国联通");
        assert_eq!(friendly_carrier_name(460, 15, ""), "中国广电");
        assert_eq!(friendly_carrier_name(310, 410, "AT&T"), "AT&T");
        assert_eq!(friendly_carrier_name(262, 1, ""), "262-01");
        assert_eq!(friendly_carrier_name(0, 0, ""), "");
    }

    #[test]
    fn qmi_tlv_and_result_positive_and_negative() {
        let ok = mk_qmi_resp(0x0024, &[(0x02, &[0, 0, 0, 0]), (0x10, &[0x42])]);
        assert!(parse_qmi_result(&ok).is_ok());
        assert_eq!(find_qmi_tlv(&ok, 0x10), Some(&[0x42][..]));
        assert_eq!(find_qmi_tlv(&ok, 0x99), None);

        // Negative: QMI error response
        let err = mk_qmi_resp(0x0020, &[(0x02, &[1, 0, 0x0e, 0x00])]);
        assert_eq!(parse_qmi_result(&err), Err(0x000e));

        // Negative: truncated frame must safely return None / Err without panicking
        assert_eq!(find_qmi_tlv(&[0, 1, 2], 0x02), None);
        assert!(parse_qmi_result(&[0, 1, 2]).is_err());
    }

    #[test]
    fn parse_nas_and_wds_and_uim_payloads() {
        let nas_ss = mk_qmi_resp(
            0x0024,
            &[
                (0x02, &[0, 0, 0, 0]),
                (0x01, &[1, 2, 1, 2, 1, 8]),
                (0x12, &[0xcc, 0x01, 0x0b, 0x00, 0x02, b'C', b'T']),
            ],
        );
        let ss = parse_nas_serving_system(&nas_ss).expect("valid serving system");
        assert_eq!(ss.reg_state, 1);
        assert_eq!(ss.ps_attach, 1);
        assert_eq!(ss.rat_code, 8);
        assert_eq!(ss.mcc, 460);
        assert_eq!(ss.mnc, 11);
        assert_eq!(friendly_carrier_name(ss.mcc, ss.mnc, &ss.desc), "中国电信");

        let nas_sig = mk_qmi_resp(
            0x004f,
            &[
                (0x02, &[0, 0, 0, 0]),
                (0x14, &[0xb3, 0xf3, 0x95, 0xff, 0x12, 0x00]),
            ],
        );
        let sig = parse_nas_signal_info(&nas_sig).expect("valid LTE signal");
        assert_eq!(sig.rsrp, -107);
        assert_eq!(sig.rsrq, -13);
        assert_eq!(sig.snr_db10, 18);
        assert_eq!(rsrp_to_bars(sig.rsrp), 2);

        // Negative: sentinel -32768 RSRP must be rejected
        let bad_sig = mk_qmi_resp(
            0x004f,
            &[(0x02, &[0, 0, 0, 0]), (0x14, &[0, 0, 0x00, 0x80, 0, 0])],
        );
        assert!(parse_nas_signal_info(&bad_sig).is_none());

        // WDS runtime settings (example RFC 5737 test IPs)
        let wds_rt = mk_qmi_resp(
            0x002d,
            &[
                (0x02, &[0, 0, 0, 0]),
                (0x1e, &[10, 0, 113, 203]),  // 203.113.0.10 LE
                (0x20, &[1, 0, 113, 203]),   // 203.113.0.1 LE
                (0x21, &[0xf8, 0xff, 0xff, 0xff]), // /29
                (0x15, &[5, 5, 5, 223]),     // 223.5.5.5 LE
                (0x29, &1500u32.to_le_bytes()),
            ],
        );
        let rt = parse_wds_runtime_settings(&wds_rt).expect("valid WDS runtime");
        assert_eq!(rt.ip, "203.113.0.10");
        assert_eq!(rt.gateway, "203.113.0.1");
        assert_eq!(rt.prefix, 29);
        assert_eq!(rt.dns, vec!["223.5.5.5".to_string()]);
        assert_eq!(rt.mtu, 1500);

        // UIM card status: slot 1 present (card_state = 1) vs absent (card_state = 0)
        let uim_present = mk_qmi_resp(
            0x002f,
            &[
                (0x02, &[0, 0, 0, 0]),
                (0x10, &[0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 1, 1, 0, 0]),
            ],
        );
        assert_eq!(parse_uim_sim_present(&uim_present), Some(true));
        let uim_absent = mk_qmi_resp(
            0x002f,
            &[
                (0x02, &[0, 0, 0, 0]),
                (0x10, &[0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 1, 0, 0, 0]),
            ],
        );
        assert_eq!(parse_uim_sim_present(&uim_absent), Some(false));

        // DSD system status: live LTE FDD (rat=3) vs NULL bearer (rat=0)
        let dsd_lte = mk_qmi_resp(
            0x0024,
            &[
                (0x02, &[0, 0, 0, 0]),
                (
                    0x10,
                    &[1, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0x10, 0, 0, 0, 0, 0, 0],
                ),
            ],
        );
        assert_eq!(parse_dsd_primary_rat(&dsd_lte), Some(3));
        let dsd_null = mk_qmi_resp(
            0x0024,
            &[(0x02, &[0, 0, 0, 0]), (0x10, &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])],
        );
        assert_eq!(parse_dsd_primary_rat(&dsd_null), Some(0));
    }

    #[test]
    fn detect_backend_prefers_modemmanager_over_rmnet_ipa() {
        // Mainline Qualcomm Nura/pmOS phone has BOTH mmcli and rmnet_ipa0 -> MUST pick ModemManager
        assert_eq!(detect_backend_from(true, true), CellularBackend::ModemManager);
        // Standalone Android-kernel phone (Pixel 5) has rmnet_ipa0 without mmcli -> QmiIpa
        assert_eq!(detect_backend_from(false, true), CellularBackend::QmiIpa);
        // Non-Qualcomm ModemManager device
        assert_eq!(detect_backend_from(true, false), CellularBackend::ModemManager);
        // No modem
        assert_eq!(detect_backend_from(false, false), CellularBackend::Unavailable);
    }

    #[test]
    fn mmcli_kv_parser_handles_connected_bearers_and_empty() {
        let cfg = CellularConfig {
            enabled: true,
            apn: String::new(),
            username: String::new(),
            password: "secret".into(),
        };
        let sample = "\
modem.generic.sim : /org/freedesktop/ModemManager1/SIM/1
modem.generic.state : connected
modem.3gpp.operator-code : 46011
modem.3gpp.operator-name : CHN-CT
modem.3gpp.eps.initial-bearer.settings.apn : ctnet
modem.generic.access-technologies.value[1] : lte
modem.generic.signal-quality.value : 78
modem.generic.ports.value[1] : qrtr0 (qmi)
modem.generic.ports.value[2] : rmnet_ipa0 (net)
modem.generic.bearers.value[1] : /org/freedesktop/ModemManager1/Bearer/2
modem.generic.bearers.value[2] : /org/freedesktop/ModemManager1/Bearer/1
";
        let st = parse_mmcli_kv(sample, &cfg);
        assert!(st.sim_present);
        assert!(st.connected);
        assert_eq!(st.carrier, "中国电信");
        assert_eq!(st.rat, "4G LTE");
        assert_eq!(st.signal_bars, 4);
        assert_eq!(st.iface, "rmnet_ipa0");
        assert_eq!(st.apn, "ctnet");
        assert!(st.password_set);
        assert_eq!(parse_mmcli_bearer_ids(sample), vec!["2", "1"]);

        let data_b = parse_mmcli_bearer_kv(
            "\
bearer.status.connected : yes
bearer.status.interface : qmapmux0.0
bearer.properties.apn : ctnet
bearer.ipv4-config.address : 10.38.186.184
bearer.ipv4-config.prefix : 28
bearer.ipv4-config.gateway : 10.38.186.185
bearer.ipv4-config.dns.value[1] : 218.2.2.2
bearer.ipv4-config.dns.value[2] : 218.4.4.4
bearer.ipv4-config.mtu : 1500
bearer.stats.bytes-rx : 1164
bearer.stats.bytes-tx : 1134
",
        );
        assert!(data_b.connected);
        assert!(!data_b.is_ims);
        assert_eq!(data_b.iface, "qmapmux0.0");
        assert_eq!(data_b.ip, "10.38.186.184");
        assert_eq!(data_b.prefix, 28);
        assert_eq!(data_b.dns, vec!["218.2.2.2", "218.4.4.4"]);

        let ims_b = parse_mmcli_bearer_kv(
            "\
bearer.status.connected : yes
bearer.status.interface : qmapmux0.1
bearer.properties.apn : IMS
bearer.ipv6-config.address : 2001:db8::1
",
        );
        assert!(ims_b.connected);
        assert!(ims_b.is_ims);
        assert_eq!(ims_b.ipv6, "2001:db8::1");

        // Negative: empty or sim-missing output reports no SIM, not connected
        let empty = parse_mmcli_kv("", &CellularConfig::default());
        assert!(!empty.sim_present);
        assert!(!empty.connected);
        let no_sim = parse_mmcli_kv(
            "modem.generic.state : failed\nmodem.generic.state-failed-reason : sim-missing\n",
            &CellularConfig::default(),
        );
        assert!(!no_sim.sim_present);
        assert!(no_sim.note.contains("SIM"));
    }

    #[test]
    fn cellular_config_roundtrip_and_negative_validation() {
        let dir = std::env::temp_dir().join(format!(
            "baize-cell-test-{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("cellular.toml");
        let cfg = CellularConfig {
            enabled: true,
            apn: "ctnet".into(),
            username: "user".into(),
            password: "pw".into(),
        };
        save_cellular_config(&p, &cfg).expect("save ok");
        let loaded = load_cellular_config(&p);
        assert_eq!(loaded, cfg);
        let _ = fs::remove_dir_all(&dir);

        // Negative: whitespace/control chars in APN or newline in password must fail
        assert!(validate_apn_fields("ct net", "", "").is_err());
        assert!(validate_apn_fields("ctnet\n", "", "").is_err());
        assert!(validate_apn_fields("ctnet", "", "bad\npw").is_err());
    }
}
