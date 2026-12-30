//! Native `nl80211` Wi-Fi signal scanner & password join manager for `baize` Settings (`app-settings`).
//!
//! Zero external dependency on `iw` or `wpa_cli` — talks directly to Linux Generic Netlink
//! `nl80211` (`TRIGGER_SCAN`, `GET_SCAN`, `GET_STATION`) so it works identically on:
//! - Google Pixel 5 (`qcacld-3.0`, where `/usr/bin/aginx-net-join` + `/etc/wifi.conf` manage links)
//! - Mainline Linux / postmarketOS / Nura phones (`ath10k`, `brcmfmac`, `mt76`, `nmcli` fallback)
//!
//! Security guarantees:
//! - Raw Wi-Fi PSKs from `/etc/wifi.conf` NEVER leave Rust into the WebView JSON payload.
//! - PSKs are passed to `/usr/bin/aginx-net-join` strictly via `AGINX_WIFI_PSK` env var (never argv).
//! - Failed joins (e.g. wrong password `rc=5`) NEVER overwrite `/etc/wifi.conf` and trigger
//!   background `/usr/libexec/aginx/net-rejoin` to heal the previously working Wi-Fi.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const WIFI_CONF_PATH: &str = "/etc/wifi.conf";
pub const WIFI_DISABLED_PATH: &str = "/etc/aginx/wifi.disabled";

/// True when Wi-Fi has not been explicitly disabled by the user (`/etc/aginx/wifi.disabled`).
pub fn wifi_is_enabled(disabled_path: &Path) -> bool {
    !disabled_path.exists()
}

/// Fast, non-blocking O(1) Wi-Fi status for the 60fps home status bar (zero subprocesses).
/// Returns `(wifi_enabled, wifi_carrier_up)`.
pub fn read_cached_wifi_bar_state() -> (bool, bool) {
    let enabled = wifi_is_enabled(Path::new(WIFI_DISABLED_PATH));
    if !enabled {
        return (false, false);
    }
    if let Ok(entries) = fs::read_dir("/sys/class/net") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("wlan") || name.starts_with("wlp") {
                let carrier = fs::read_to_string(e.path().join("carrier"))
                    .map(|s| s.trim() == "1")
                    .unwrap_or(false);
                if carrier {
                    return (true, true);
                }
            }
        }
    }
    (true, false)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub bssid: String,
    pub freq_mhz: u32,
    pub band: String,
    pub signal_dbm: i32,
    pub signal_bars: u8,
    pub security: String,
    pub secured: bool,
    pub sae_only: bool,
    pub connected: bool,
    pub saved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedWifiEntry {
    pub slot: Option<u32>, // None = current ssid/psk, Some(1..=4) = altN
    pub ssid: String,
    pub psk: String,
}

/// Convert Wi-Fi RSSI in dBm to a 0..=4 bar count.
pub fn dbm_to_bars(dbm: i32) -> u8 {
    if dbm >= -55 {
        4
    } else if dbm >= -67 {
        3
    } else if dbm >= -76 {
        2
    } else if dbm >= -85 {
        1
    } else {
        0
    }
}

pub fn freq_to_band(freq_mhz: u32) -> &'static str {
    if freq_mhz >= 5900 {
        "6G"
    } else if freq_mhz >= 4900 {
        "5G"
    } else if freq_mhz > 0 {
        "2.4G"
    } else {
        ""
    }
}

/// Parse `/etc/wifi.conf` into saved SSID/PSK entries (current + `alt1..alt4`).
/// Raw PSK stays strictly inside Rust and is never serialized to the WebView.
pub fn parse_wifi_conf(raw: &str) -> Vec<SavedWifiEntry> {
    let mut cur_ssid = String::new();
    let mut cur_psk = String::new();
    let mut alts: BTreeMap<u32, (String, String)> = BTreeMap::new();

    for line in raw.lines() {
        let t = line.trim_end_matches('\r');
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(v) = t.strip_prefix("ssid=") {
            if cur_ssid.is_empty() {
                cur_ssid = v.to_string();
            }
        } else if let Some(v) = t.strip_prefix("psk=") {
            if cur_psk.is_empty() {
                cur_psk = v.to_string();
            }
        } else if let Some(rest) = t.strip_prefix("alt") {
            if let Some((num_s, field)) = rest.split_once('_')
                && let Ok(slot) = num_s.parse::<u32>()
                && (1..=wificonf::ALT_MAX).contains(&slot)
            {
                let ent = alts.entry(slot).or_default();
                if let Some(v) = field.strip_prefix("ssid=") {
                    ent.0 = v.to_string();
                } else if let Some(v) = field.strip_prefix("psk=") {
                    ent.1 = v.to_string();
                }
            }
        }
    }

    let mut out = Vec::new();
    if !cur_ssid.is_empty() {
        out.push(SavedWifiEntry {
            slot: None,
            ssid: cur_ssid,
            psk: cur_psk,
        });
    }
    for (slot, (s, p)) in alts {
        if !s.is_empty() {
            out.push(SavedWifiEntry {
                slot: Some(slot),
                ssid: s,
                psk: p,
            });
        }
    }
    out
}

/// Remove a saved SSID from `/etc/wifi.conf` text (refuses removing the sole current network
/// unless an `altN` exists or caller explicitly clears it; preserves unrelated comments).
pub fn remove_saved_ssid_from_conf(existing: &str, target_ssid: &str) -> Result<String, String> {
    let entries = parse_wifi_conf(existing);
    let mut found_alt: Option<u32> = None;
    let mut is_current = false;
    for e in &entries {
        if e.ssid == target_ssid {
            match e.slot {
                None => is_current = true,
                Some(n) => found_alt = Some(n),
            }
        }
    }
    if is_current {
        return Err("当前正在使用的 Wi-Fi 不能直接忘记，请先切换到其他网络".into());
    }
    let Some(slot) = found_alt else {
        return Err(format!("未在已保存列表中找到「{target_ssid}」"));
    };
    let prefix_s = format!("alt{slot}_ssid=");
    let prefix_p = format!("alt{slot}_psk=");
    let mut out = String::new();
    for line in existing.lines() {
        if line.starts_with(&prefix_s) || line.starts_with(&prefix_p) {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    Ok(out)
}

pub fn validate_wifi_credentials(ssid: &str, psk: &str) -> Result<(String, String), String> {
    let s = ssid.trim();
    if s.is_empty() {
        return Err("Wi-Fi 名称（SSID）不能为空".into());
    }
    if s.len() > 32 {
        return Err("Wi-Fi 名称不能超过 32 字节".into());
    }
    if s.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
        return Err("Wi-Fi 名称包含非法控制字符".into());
    }
    let p = psk;
    if p.bytes().any(|b| b == 0 || b == b'\n' || b == b'\r') {
        return Err("Wi-Fi 密码包含非法换行或控制字符".into());
    }
    if !p.is_empty() && (p.len() < 8 || p.len() > 63) {
        return Err("WPA2 Wi-Fi 密码长度须为 8 到 63 位（开放网络可留空）".into());
    }
    Ok((s.to_string(), p.to_string()))
}

/// Raw BSS parsed from `NL80211_CMD_GET_SCAN` IEs.
#[derive(Debug, Clone)]
pub struct RawBss {
    pub ssid: String,
    pub bssid: [u8; 6],
    pub freq_mhz: u32,
    pub signal_dbm: i32,
    pub cap_privacy: bool,
    pub has_rsn: bool,
    pub has_wpa: bool,
    pub has_psk: bool,
    pub has_sae: bool,
    pub associated: bool,
}

/// Parse 802.11 Information Elements (`NL80211_BSS_INFORMATION_ELEMENTS`) into
/// `(ssid, has_rsn, has_wpa, has_psk, has_sae)`.
pub fn parse_80211_ies(ies: &[u8]) -> (String, bool, bool, bool, bool) {
    let mut ssid = String::new();
    let mut has_rsn = false;
    let mut has_wpa = false;
    let mut has_psk = false;
    let mut has_sae = false;

    let mut i = 0usize;
    while i + 2 <= ies.len() {
        let id = ies[i];
        let len = ies[i + 1] as usize;
        if i + 2 + len > ies.len() {
            break;
        }
        let body = &ies[i + 2..i + 2 + len];
        if id == 0 && len > 0 && len <= 32 {
            // Hidden beacons zero-fill the SSID bytes
            if body.iter().any(|&b| b != 0) {
                ssid = String::from_utf8_lossy(body).to_string();
            }
        } else if id == 0x30 && len >= 12 {
            // RSNE: ver(2) + grp(4) + pairwise_cnt(2) + pairwise(4*pc) + akm_cnt(2) + akm(4*ac)
            has_rsn = true;
            let pc = u16::from_le_bytes([body[6], body[7]]) as usize;
            let ao = 8usize.saturating_add(4usize.saturating_mul(pc));
            if ao + 2 <= len {
                let ac = u16::from_le_bytes([body[ao], body[ao + 1]]) as usize;
                for k in 0..ac {
                    let off = ao + 2 + 4 * k;
                    if off + 4 <= len && body[off..off + 3] == [0x00, 0x0f, 0xac] {
                        match body[off + 3] {
                            2 | 6 => has_psk = true, // PSK / PSK-SHA256
                            8 => has_sae = true,     // SAE (WPA3)
                            _ => {}
                        }
                    }
                }
            }
        } else if id == 0xdd && len >= 4 && body[0..4] == [0x00, 0x50, 0xf2, 0x01] {
            // Legacy WPA1 vendor IE
            has_wpa = true;
            has_psk = true;
        }
        i += 2 + len;
    }

    (ssid, has_rsn, has_wpa, has_psk, has_sae)
}

/// Deduplicate raw BSS entries by SSID, preserving associated BSS first, then
/// WPA2-PSK-compatible BSS over SAE-only BSS, then strongest signal.
pub fn dedup_and_rank_networks(
    raw: &[RawBss],
    saved_ssids: &HashSet<String>,
    active_ssid_hint: Option<&str>,
) -> Vec<WifiNetwork> {
    let mut best: BTreeMap<String, RawBss> = BTreeMap::new();

    for bss in raw {
        if bss.ssid.trim().is_empty() {
            continue;
        }
        let sae_only = bss.has_sae && !bss.has_psk;
        match best.get(&bss.ssid) {
            None => {
                best.insert(bss.ssid.clone(), bss.clone());
            }
            Some(cur) => {
                let cur_sae_only = cur.has_sae && !cur.has_psk;
                let better = (bss.associated && !cur.associated)
                    || (bss.associated == cur.associated
                        && ((!sae_only && cur_sae_only)
                            || (sae_only == cur_sae_only && bss.signal_dbm > cur.signal_dbm)));
                if better {
                    best.insert(bss.ssid.clone(), bss.clone());
                }
            }
        }
    }

    let mut out: Vec<WifiNetwork> = best
        .into_values()
        .map(|b| {
            let sae_only = b.has_sae && !b.has_psk;
            let (security, secured) = if b.has_rsn && b.has_sae && b.has_psk {
                ("WPA2/WPA3", true)
            } else if sae_only {
                ("WPA3", true)
            } else if b.has_rsn {
                ("WPA2", true)
            } else if b.has_wpa {
                ("WPA", true)
            } else if b.cap_privacy {
                ("WEP/加密", true)
            } else {
                ("开放", false)
            };
            let connected = b.associated
                || active_ssid_hint.is_some_and(|h| !h.is_empty() && h == b.ssid);
            let bssid = format!(
                "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
                b.bssid[0], b.bssid[1], b.bssid[2], b.bssid[3], b.bssid[4], b.bssid[5]
            );
            WifiNetwork {
                saved: saved_ssids.contains(&b.ssid),
                ssid: b.ssid,
                bssid,
                freq_mhz: b.freq_mhz,
                band: freq_to_band(b.freq_mhz).to_string(),
                signal_dbm: b.signal_dbm,
                signal_bars: dbm_to_bars(b.signal_dbm),
                security: security.to_string(),
                secured,
                sae_only,
                connected,
            }
        })
        .collect();

    out.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.signal_dbm.cmp(&a.signal_dbm))
            .then_with(|| a.ssid.cmp(&b.ssid))
    });
    out
}

fn detect_wlan_iface() -> String {
    if Path::new("/sys/class/net/wlan0").exists() {
        return "wlan0".to_string();
    }
    if let Ok(rd) = fs::read_dir("/sys/class/net") {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().to_string();
            if ent.path().join("wireless").exists() || name.starts_with("wl") {
                return name;
            }
        }
    }
    "wlan0".to_string()
}

fn read_iface_ipv4(iface: &str) -> String {
    let Ok(out) = Command::new("ip").args(["addr", "show", iface]).output() else {
        return String::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("inet ")
            && let Some(cidr) = rest.split_whitespace().next()
        {
            return cidr.split('/').next().unwrap_or("").to_string();
        }
    }
    String::new()
}

#[cfg(target_os = "linux")]
mod nl80211_linux {
    use super::{parse_80211_ies, RawBss};
    use std::ffi::CString;
    use std::mem;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::time::Duration;

    const AF_NETLINK: libc::c_int = 16;
    const SOCK_RAW: libc::c_int = 3;
    const NETLINK_GENERIC: libc::c_int = 16;
    const GENL_ID_CTRL: u16 = 0x10;

    const NLM_F_REQUEST: u16 = 0x01;
    const NLM_F_ACK: u16 = 0x04;
    const NLM_F_ROOT: u16 = 0x100;
    const NLM_F_MATCH: u16 = 0x200;
    const NLM_F_DUMP: u16 = NLM_F_ROOT | NLM_F_MATCH;

    const NLMSG_ERROR: u16 = 2;
    const NLMSG_DONE: u16 = 3;

    const CTRL_CMD_GETFAMILY: u8 = 3;
    const CTRL_ATTR_FAMILY_ID: u16 = 1;
    const CTRL_ATTR_FAMILY_NAME: u16 = 2;

    const NL80211_CMD_GET_STATION: u8 = 17;
    const NL80211_CMD_GET_SCAN: u8 = 32;
    const NL80211_CMD_TRIGGER_SCAN: u8 = 33;

    const NL80211_ATTR_IFINDEX: u16 = 3;
    const NL80211_ATTR_STA_INFO: u16 = 21;
    const NL80211_ATTR_IE: u16 = 42;
    const NL80211_ATTR_SCAN_SSIDS: u16 = 45;
    const NL80211_ATTR_BSS: u16 = 47;

    const NL80211_BSS_BSSID: u16 = 1;
    const NL80211_BSS_FREQUENCY: u16 = 2;
    const NL80211_BSS_CAPABILITY: u16 = 5;
    const NL80211_BSS_INFORMATION_ELEMENTS: u16 = 6;
    const NL80211_BSS_SIGNAL_MBM: u16 = 7;
    const NL80211_BSS_STATUS: u16 = 9;
    const NL80211_BSS_BEACON_IES: u16 = 11;

    const NLA_F_NESTED: u16 = 0x8000;

    const NL80211_STA_INFO_SIGNAL: u16 = 7;
    const NL80211_STA_INFO_SIGNAL_AVG: u16 = 13;

    // Minimal WPA2 RSNE required by qcacld-3.0 TRIGGER_SCAN (see wifi-join.c)
    const RSNE_IE: &[u8] = &[
        0x30, 0x14, 0x01, 0x00, 0x00, 0x0f, 0xac, 0x04, 0x01, 0x00, 0x00, 0x0f, 0xac, 0x04, 0x01,
        0x00, 0x00, 0x0f, 0xac, 0x02, 0x00, 0x00,
    ];

    fn align4(n: usize) -> usize {
        (n + 3) & !3
    }

    fn put_nla(buf: &mut Vec<u8>, attr_type: u16, data: &[u8]) {
        let len = (4 + data.len()) as u16;
        buf.extend_from_slice(&len.to_ne_bytes());
        buf.extend_from_slice(&attr_type.to_ne_bytes());
        buf.extend_from_slice(data);
        let pad = align4(buf.len()) - buf.len();
        buf.resize(buf.len() + pad, 0);
    }

    fn build_genl_msg(msg_type: u16, flags: u16, seq: u32, cmd: u8, attrs: &[u8]) -> Vec<u8> {
        let total = 16 + 4 + attrs.len();
        let mut buf = Vec::with_capacity(total);
        // nlmsghdr (16 bytes)
        buf.extend_from_slice(&(total as u32).to_ne_bytes());
        buf.extend_from_slice(&msg_type.to_ne_bytes());
        buf.extend_from_slice(&(NLM_F_REQUEST | flags).to_ne_bytes());
        buf.extend_from_slice(&seq.to_ne_bytes());
        buf.extend_from_slice(&0u32.to_ne_bytes()); // pid
        // genlmsghdr (4 bytes)
        buf.push(cmd);
        buf.push(1); // version
        buf.extend_from_slice(&0u16.to_ne_bytes());
        buf.extend_from_slice(attrs);
        buf
    }

    struct NlSock {
        fd: OwnedFd,
        fam: u16,
    }

    impl NlSock {
        fn open() -> Result<Self, String> {
            let raw = unsafe { libc::socket(AF_NETLINK, SOCK_RAW, NETLINK_GENERIC) };
            if raw < 0 {
                return Err(format!("打开 netlink 套接字失败: {}", std::io::Error::last_os_error()));
            }
            let fd = unsafe { OwnedFd::from_raw_fd(raw) };
            let mut sa: libc::sockaddr_nl = unsafe { mem::zeroed() };
            sa.nl_family = AF_NETLINK as libc::sa_family_t;
            let rc = unsafe {
                libc::bind(
                    fd.as_raw_fd(),
                    &sa as *const libc::sockaddr_nl as *const libc::sockaddr,
                    mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
                )
            };
            if rc < 0 {
                return Err(format!("绑定 netlink 失败: {}", std::io::Error::last_os_error()));
            }
            let mut sock = Self { fd, fam: 0 };
            sock.fam = sock.resolve_nl80211_family()?;
            Ok(sock)
        }

        fn send_msg(&self, msg: &[u8]) -> Result<(), String> {
            let mut sa: libc::sockaddr_nl = unsafe { mem::zeroed() };
            sa.nl_family = AF_NETLINK as libc::sa_family_t;
            let n = unsafe {
                libc::sendto(
                    self.fd.as_raw_fd(),
                    msg.as_ptr() as *const libc::c_void,
                    msg.len(),
                    0,
                    &sa as *const libc::sockaddr_nl as *const libc::sockaddr,
                    mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
                )
            };
            if n < 0 {
                return Err(format!("发送 nl80211 消息失败: {}", std::io::Error::last_os_error()));
            }
            Ok(())
        }

        fn recv_loop<F>(&self, expected_seq: u32, timeout_ms: i32, mut on_msg: F) -> Result<(), i32>
        where
            F: FnMut(u16, &[u8]) -> bool,
        {
            let mut pfd = libc::pollfd {
                fd: self.fd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let mut rbuf = vec![0u8; 65536];
            let mut waited = 0i32;

            loop {
                let prc = unsafe { libc::poll(&mut pfd, 1, 150) };
                if prc < 0 {
                    return Err(-1);
                }
                if prc == 0 {
                    waited += 150;
                    if waited >= timeout_ms {
                        return Ok(());
                    }
                    continue;
                }
                let n = unsafe {
                    libc::recv(
                        self.fd.as_raw_fd(),
                        rbuf.as_mut_ptr() as *mut libc::c_void,
                        rbuf.len(),
                        0,
                    )
                };
                if n <= 0 {
                    return Err(-1);
                }
                let slice = &rbuf[..n as usize];
                let mut off = 0usize;
                while off + 16 <= slice.len() {
                    let nlmsg_len =
                        u32::from_ne_bytes(slice[off..off + 4].try_into().unwrap()) as usize;
                    let nlmsg_type =
                        u16::from_ne_bytes(slice[off + 4..off + 6].try_into().unwrap());
                    let nlmsg_seq =
                        u32::from_ne_bytes(slice[off + 8..off + 12].try_into().unwrap());
                    if nlmsg_len < 16 || off + nlmsg_len > slice.len() {
                        break;
                    }
                    if expected_seq != 0 && nlmsg_seq != expected_seq {
                        off += align4(nlmsg_len);
                        continue;
                    }
                    let payload = &slice[off + 16..off + nlmsg_len];
                    if nlmsg_type == NLMSG_DONE {
                        return Ok(());
                    }
                    if nlmsg_type == NLMSG_ERROR {
                        if payload.len() >= 4 {
                            let err = i32::from_ne_bytes(payload[0..4].try_into().unwrap());
                            if err != 0 {
                                return Err(err);
                            }
                            return Ok(()); // ACK
                        }
                        return Ok(());
                    }
                    if on_msg(nlmsg_type, payload) {
                        return Ok(());
                    }
                    off += align4(nlmsg_len);
                }
            }
        }

        fn resolve_nl80211_family(&self) -> Result<u16, String> {
            let mut attrs = Vec::new();
            put_nla(&mut attrs, CTRL_ATTR_FAMILY_NAME, b"nl80211\0");
            // Do NOT set NLM_F_ACK on GETFAMILY — kernel replies with NEWFAMILY directly
            // (and NLMSG_ERROR only on error), keeping the socket queue spotless.
            let msg = build_genl_msg(GENL_ID_CTRL, 0, 1, CTRL_CMD_GETFAMILY, &attrs);
            self.send_msg(&msg)?;
            let mut found = 0u16;
            let _ = self.recv_loop(1, 1500, |mtype, payload| {
                if mtype != GENL_ID_CTRL || payload.len() < 4 {
                    return false;
                }
                iter_nlas(&payload[4..], |t, d| {
                    if t == CTRL_ATTR_FAMILY_ID && d.len() >= 2 {
                        found = u16::from_ne_bytes([d[0], d[1]]);
                    }
                });
                found != 0
            });
            if found == 0 {
                return Err("内核未注册 nl80211 Wi-Fi 驱动接口".into());
            }
            Ok(found)
        }
    }

    fn iter_nlas<'a, F>(mut buf: &'a [u8], mut f: F)
    where
        F: FnMut(u16, &'a [u8]),
    {
        while buf.len() >= 4 {
            let len = u16::from_ne_bytes([buf[0], buf[1]]) as usize;
            let typ = u16::from_ne_bytes([buf[2], buf[3]]) & 0x3fff;
            if len < 4 || len > buf.len() {
                break;
            }
            f(typ, &buf[4..len]);
            let step = align4(len);
            if step >= buf.len() {
                break;
            }
            buf = &buf[step..];
        }
    }

    fn if_nametoindex(iface: &str) -> Result<u32, String> {
        let c = CString::new(iface).map_err(|_| "无效网卡名".to_string())?;
        let idx = unsafe { libc::if_nametoindex(c.as_ptr()) };
        if idx == 0 {
            return Err(format!("未找到无线网卡 {iface}"));
        }
        Ok(idx)
    }

    fn parse_bss_attr(buf: &[u8]) -> Option<RawBss> {
        let mut bssid = [0u8; 6];
        let mut freq = 0u32;
        let mut sig_mbm = -10000i32;
        let mut cap = 0u16;
        let mut associated = false;
        let mut ies: &[u8] = &[];
        let mut beacon_ies: &[u8] = &[];

        iter_nlas(buf, |t, d| match t {
            NL80211_BSS_BSSID if d.len() >= 6 => bssid.copy_from_slice(&d[..6]),
            NL80211_BSS_FREQUENCY if d.len() >= 4 => {
                freq = u32::from_ne_bytes(d[..4].try_into().unwrap());
            }
            NL80211_BSS_SIGNAL_MBM if d.len() >= 4 => {
                sig_mbm = i32::from_ne_bytes(d[..4].try_into().unwrap());
            }
            NL80211_BSS_CAPABILITY if d.len() >= 2 => {
                cap = u16::from_ne_bytes([d[0], d[1]]);
            }
            NL80211_BSS_STATUS if d.len() >= 4 => {
                // Kernel only attaches NL80211_BSS_STATUS for active BSS (0=AUTH, 1=ASSOC, 2=IBSS)
                let st = u32::from_ne_bytes(d[..4].try_into().unwrap());
                if st <= 2 {
                    associated = true;
                }
            }
            NL80211_BSS_INFORMATION_ELEMENTS => {
                ies = d;
            }
            NL80211_BSS_BEACON_IES => {
                beacon_ies = d;
            }
            _ => {}
        });

        let active_ies = if !ies.is_empty() { ies } else { beacon_ies };
        let (ssid, has_rsn, has_wpa, has_psk, has_sae) = parse_80211_ies(active_ies);
        Some(RawBss {
            ssid,
            bssid,
            freq_mhz: freq,
            signal_dbm: sig_mbm / 100,
            cap_privacy: (cap & 0x0010) != 0,
            has_rsn,
            has_wpa,
            has_psk,
            has_sae,
            associated,
        })
    }

    /// Dump currently cached `nl80211` scan results (fast, non-disruptive).
    pub fn dump_scan(iface: &str) -> Result<Vec<RawBss>, String> {
        let ifidx = if_nametoindex(iface)?;
        let sock = NlSock::open()?;
        let mut attrs = Vec::new();
        put_nla(&mut attrs, NL80211_ATTR_IFINDEX, &ifidx.to_ne_bytes());
        let msg = build_genl_msg(sock.fam, NLM_F_DUMP, 20, NL80211_CMD_GET_SCAN, &attrs);
        sock.send_msg(&msg)?;
        let mut out = Vec::new();
        let _ = sock.recv_loop(20, 3000, |_, payload| {
            if payload.len() < 4 {
                return false;
            }
            iter_nlas(&payload[4..], |t, d| {
                if t == NL80211_ATTR_BSS
                    && let Some(bss) = parse_bss_attr(d)
                {
                    out.push(bss);
                }
            });
            false
        });
        Ok(out)
    }

    /// Trigger a fresh wildcard `nl80211` scan (never disconnects active Wi-Fi) then dump results.
    pub fn trigger_and_dump_scan(iface: &str) -> Result<Vec<RawBss>, String> {
        let ifidx = if_nametoindex(iface)?;
        let sock = NlSock::open()?;

        let mut attrs = Vec::new();
        put_nla(&mut attrs, NL80211_ATTR_IFINDEX, &ifidx.to_ne_bytes());
        // Include wildcard SSID list (1 empty SSID, NLA_F_NESTED) + minimal RSNE for qcacld-3.0
        let mut ssids = Vec::new();
        put_nla(&mut ssids, 1, &[]);
        put_nla(&mut attrs, NL80211_ATTR_SCAN_SSIDS | NLA_F_NESTED, &ssids);
        put_nla(&mut attrs, NL80211_ATTR_IE, RSNE_IE);

        let trig = build_genl_msg(sock.fam, NLM_F_ACK, 10, NL80211_CMD_TRIGGER_SCAN, &attrs);
        if sock.send_msg(&trig).is_ok() {
            match sock.recv_loop(10, 1500, |_, _| false) {
                Ok(()) => std::thread::sleep(Duration::from_millis(2600)),
                Err(-16) => {
                    // -EBUSY: scan already in progress; wait briefly then dump results
                    std::thread::sleep(Duration::from_millis(1200));
                }
                Err(_) => {
                    // Retry minimal trigger without extra IEs (some mainline drivers reject IE on wildcard scan)
                    let mut min_attrs = Vec::new();
                    put_nla(&mut min_attrs, NL80211_ATTR_IFINDEX, &ifidx.to_ne_bytes());
                    let trig2 =
                        build_genl_msg(sock.fam, NLM_F_ACK, 11, NL80211_CMD_TRIGGER_SCAN, &min_attrs);
                    if sock.send_msg(&trig2).is_ok() && sock.recv_loop(11, 1200, |_, _| false).is_ok() {
                        std::thread::sleep(Duration::from_millis(2400));
                    }
                }
            }
        }
        dump_scan(iface)
    }

    /// Read live associated AP RSSI in dBm via `NL80211_CMD_GET_STATION`.
    pub fn read_station_signal_dbm(iface: &str) -> Option<i32> {
        let ifidx = if_nametoindex(iface).ok()?;
        let sock = NlSock::open().ok()?;
        let mut attrs = Vec::new();
        put_nla(&mut attrs, NL80211_ATTR_IFINDEX, &ifidx.to_ne_bytes());
        let msg = build_genl_msg(sock.fam, NLM_F_DUMP, 30, NL80211_CMD_GET_STATION, &attrs);
        sock.send_msg(&msg).ok()?;
        let mut sig: Option<i32> = None;
        let _ = sock.recv_loop(30, 1200, |_, payload| {
            if payload.len() < 4 {
                return false;
            }
            iter_nlas(&payload[4..], |t, d| {
                if t == NL80211_ATTR_STA_INFO {
                    iter_nlas(d, |st, sd| {
                        if (st == NL80211_STA_INFO_SIGNAL || st == NL80211_STA_INFO_SIGNAL_AVG)
                            && !sd.is_empty()
                            && sig.is_none()
                        {
                            sig = Some((sd[0] as i8) as i32);
                        }
                    });
                }
            });
            sig.is_some()
        });
        sig
    }
}

#[cfg(not(target_os = "linux"))]
mod nl80211_linux {
    use super::RawBss;
    pub fn dump_scan(_iface: &str) -> Result<Vec<RawBss>, String> {
        Ok(Vec::new())
    }
    pub fn trigger_and_dump_scan(_iface: &str) -> Result<Vec<RawBss>, String> {
        Ok(Vec::new())
    }
    pub fn read_station_signal_dbm(_iface: &str) -> Option<i32> {
        None
    }
}

/// Fast, non-disruptive live Wi-Fi summary for Settings overview and header card.
pub fn wifi_status(conf_path: &Path) -> Value {
    wifi_status_with_flag(conf_path, Path::new(WIFI_DISABLED_PATH))
}

pub fn wifi_status_with_flag(conf_path: &Path, disabled_path: &Path) -> Value {
    let enabled = wifi_is_enabled(disabled_path);
    let iface = detect_wlan_iface();
    let ip = if enabled {
        read_iface_ipv4(&iface)
    } else {
        String::new()
    };
    let saved_entries = fs::read_to_string(conf_path)
        .map(|s| parse_wifi_conf(&s))
        .unwrap_or_default();
    let saved_ssids: HashSet<String> = saved_entries.iter().map(|e| e.ssid.clone()).collect();
    let conf_cur = saved_entries
        .iter()
        .find(|e| e.slot.is_none())
        .map(|e| e.ssid.clone())
        .unwrap_or_default();

    let (current_ssid, signal_dbm, freq_mhz, connected) = if enabled {
        let cached_bss = nl80211_linux::dump_scan(&iface).unwrap_or_default();
        let assoc = cached_bss.iter().find(|b| b.associated);
        let sta_sig = nl80211_linux::read_station_signal_dbm(&iface);

        let cur = assoc
            .map(|b| b.ssid.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| if !ip.is_empty() { conf_cur.clone() } else { String::new() });
        let sig = sta_sig.or_else(|| assoc.map(|b| b.signal_dbm));
        let freq = assoc.map(|b| b.freq_mhz).unwrap_or(0);
        let conn = !ip.is_empty() || assoc.is_some();
        (cur, sig, freq, conn)
    } else {
        (String::new(), None, 0, false)
    };

    let saved_list: Vec<Value> = saved_entries
        .iter()
        .map(|e| {
            json!({
                "ssid": e.ssid,
                "is_current": e.ssid == current_ssid && connected,
                "has_psk": !e.psk.is_empty(),
            })
        })
        .collect();
    let _ = saved_ssids;

    json!({
        "enabled": enabled,
        "interface": iface,
        "connected": connected,
        "ssid": current_ssid,
        "ip": ip,
        "signal_dbm": signal_dbm,
        "signal_bars": signal_dbm.map(dbm_to_bars).unwrap_or(if connected { 3 } else { 0 }),
        "freq_mhz": freq_mhz,
        "band": freq_to_band(freq_mhz),
        "saved": saved_list,
    })
}

/// Persist Wi-Fi ON/OFF toggle (`/etc/aginx/wifi.disabled`), tear down or bring up the WLAN
/// interface immediately, and promote cellular 4G DNS immediately when switching Wi-Fi off.
pub fn settings_wifi_toggle(
    conf_path: &Path,
    disabled_path: &Path,
    enable: bool,
) -> Result<Value, String> {
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    let iface = detect_wlan_iface();
    if !enable {
        if let Some(parent) = disabled_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
        }
        fs::write(disabled_path, b"1\n").map_err(|e| format!("写入 Wi-Fi 关闭标记失败: {e}"))?;

        #[cfg(target_os = "linux")]
        {
            if !Path::new("/usr/bin/aginx-net-join").is_file()
                && (Path::new("/usr/bin/nmcli").is_file() || Path::new("/bin/nmcli").is_file())
            {
                let _ = Command::new("nmcli").args(["radio", "wifi", "off"]).status();
            } else {
                let _ = Command::new("killall")
                    .args(["wpa_supplicant"])
                    .stderr(Stdio::null())
                    .status();
                let _ = Command::new("ip")
                    .args(["route", "del", "default", "dev", &iface])
                    .stderr(Stdio::null())
                    .status();
                let _ = Command::new("ip")
                    .args(["addr", "flush", "dev", &iface])
                    .stderr(Stdio::null())
                    .status();
                let _ = Command::new("ip")
                    .args(["link", "set", &iface, "down"])
                    .stderr(Stdio::null())
                    .status();
            }
            // Instant 0ms DNS failover to 4G cellular when mobile data is active.
            let cell_resolv = Path::new(crate::settings_cellular::CELLULAR_RESOLV_PATH);
            if cell_resolv.is_file()
                && let Ok(body) = fs::read_to_string(cell_resolv)
                && !body.trim().is_empty()
            {
                let _ = fs::write("/etc/resolv.conf", body);
                let _ = fs::remove_file("/run/aginx-warn/net");
            }
        }
    } else {
        if disabled_path.exists() {
            fs::remove_file(disabled_path).map_err(|e| format!("移除 Wi-Fi 关闭标记失败: {e}"))?;
        }
        #[cfg(target_os = "linux")]
        {
            if !Path::new("/usr/bin/aginx-net-join").is_file()
                && (Path::new("/usr/bin/nmcli").is_file() || Path::new("/bin/nmcli").is_file())
            {
                let _ = Command::new("nmcli").args(["radio", "wifi", "on"]).status();
            } else {
                let _ = Command::new("ip")
                    .args(["link", "set", &iface, "up"])
                    .stderr(Stdio::null())
                    .status();
                if conf_path.is_file() {
                    spawn_background_rejoin();
                }
            }
        }
    }

    let status = wifi_status_with_flag(conf_path, disabled_path);
    Ok(json!({
        "ok": true,
        "enabled": enable,
        "status": status,
    }))
}

/// Trigger an active nearby Wi-Fi scan and return deduplicated networks with live signal dBm.
pub fn settings_wifi_scan(conf_path: &Path) -> Result<Value, String> {
    if !wifi_is_enabled(Path::new(WIFI_DISABLED_PATH)) {
        return Err("Wi-Fi 已关闭，请先开启 Wi-Fi 后再扫描附近信号".into());
    }
    let iface = detect_wlan_iface();
    let _ = Command::new("ip").args(["link", "set", &iface, "up"]).status();
    let raw = nl80211_linux::trigger_and_dump_scan(&iface)?;
    let saved_entries = fs::read_to_string(conf_path)
        .map(|s| parse_wifi_conf(&s))
        .unwrap_or_default();
    let saved_ssids: HashSet<String> = saved_entries.iter().map(|e| e.ssid.clone()).collect();
    let status = wifi_status(conf_path);
    let active_hint = status
        .get("ssid")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());

    let networks = dedup_and_rank_networks(&raw, &saved_ssids, active_hint);
    Ok(json!({
        "ok": true,
        "status": status,
        "networks": networks,
    }))
}

fn persist_wifi_conf(conf_path: &Path, ssid: &str, psk: &str) -> Result<(), String> {
    let existing = fs::read_to_string(conf_path).unwrap_or_default();
    let next = wificonf::rewrite(&existing, ssid, psk);
    if let Some(parent) = conf_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
    }
    let tmp = conf_path.with_extension(format!("conf.tmp.{}", std::process::id()));
    fs::write(&tmp, next.as_bytes()).map_err(|e| format!("写入临时 Wi-Fi 配置失败: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, conf_path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("保存 Wi-Fi 配置失败: {e}")
    })?;
    Ok(())
}

fn spawn_background_rejoin() {
    if Path::new("/usr/libexec/aginx/net-rejoin").is_file() {
        let _ = Command::new("/usr/libexec/aginx/net-rejoin")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Join a Wi-Fi network (with newly typed PSK or server-side saved PSK), acquire DHCP lease,
/// and persist to `/etc/wifi.conf` (`0600`) ONLY after connection succeeds.
pub fn settings_wifi_connect(
    conf_path: &Path,
    ssid: &str,
    psk_input: &str,
    use_saved: bool,
) -> Result<Value, String> {
    let resolved_psk = if use_saved && psk_input.is_empty() {
        let existing = fs::read_to_string(conf_path).unwrap_or_default();
        parse_wifi_conf(&existing)
            .into_iter()
            .find(|e| e.ssid == ssid.trim())
            .map(|e| e.psk)
            .unwrap_or_default()
    } else {
        psk_input.to_string()
    };

    let (clean_ssid, clean_psk) = validate_wifi_credentials(ssid, &resolved_psk)?;
    // Explicitly connecting to a Wi-Fi network re-enables Wi-Fi if it was previously toggled off.
    let _ = fs::remove_file(WIFI_DISABLED_PATH);
    let iface = detect_wlan_iface();

    if Path::new("/usr/bin/aginx-net-join").is_file() {
        let _ = Command::new("ip").args(["link", "set", &iface, "up"]).status();
        let out = Command::new("/usr/bin/aginx-net-join")
            .args([&iface, &clean_ssid])
            .env("AGINX_WIFI_PSK", &clean_psk)
            .output()
            .map_err(|e| format!("启动 aginx-net-join 失败: {e}"))?;
        let rc = out.status.code().unwrap_or(-1);
        if rc != 0 {
            spawn_background_rejoin();
            let msg = match rc {
                2 => format!("未扫描到「{clean_ssid}」，请确认 Wi-Fi 已开启或靠近路由器"),
                3 => format!("连接「{clean_ssid}」握手超时，请检查密码或路由器是否仅支持 WPA3"),
                4 => format!("路由器拒绝连接「{clean_ssid}」"),
                5 => format!("「{clean_ssid}」密码错误，请重新输入（已自动恢复原网络）"),
                _ => format!("连接「{clean_ssid}」失败（exit={rc}）"),
            };
            return Err(msg);
        }

        // Flush old IP and request fresh DHCP lease on newly associated AP
        let _ = Command::new("ip").args(["addr", "flush", "dev", &iface]).status();
        let dhcp_ok = Command::new("udhcpc")
            .args(["-i", &iface, "-n", "-q", "-t", "6", "-T", "3"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !dhcp_ok {
            spawn_background_rejoin();
            return Err(format!("已关联「{clean_ssid}」，但 DHCP 获取 IP 失败，正在恢复原网络"));
        }

        persist_wifi_conf(conf_path, &clean_ssid, &clean_psk)?;
        let st = wifi_status(conf_path);
        return Ok(json!({
            "ok": true,
            "ssid": clean_ssid,
            "ip": st.get("ip").and_then(|v| v.as_str()).unwrap_or(""),
            "status": st,
        }));
    }

    // Mainline postmarketOS / NetworkManager fallback
    let mut cmd = Command::new("nmcli");
    cmd.args(["dev", "wifi", "connect", &clean_ssid]);
    if !clean_psk.is_empty() {
        cmd.args(["password", &clean_psk]);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("当前设备无 aginx-net-join 且 nmcli 不可用: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("连接「{clean_ssid}」失败: {stderr}"));
    }
    let st = wifi_status(conf_path);
    Ok(json!({
        "ok": true,
        "ssid": clean_ssid,
        "ip": st.get("ip").and_then(|v| v.as_str()).unwrap_or(""),
        "status": st,
    }))
}

pub fn settings_wifi_forget(conf_path: &Path, ssid: &str) -> Result<Value, String> {
    let target = ssid.trim();
    if target.is_empty() {
        return Err("SSID 不能为空".into());
    }
    let existing = fs::read_to_string(conf_path).unwrap_or_default();
    let next = remove_saved_ssid_from_conf(&existing, target)?;
    let tmp = conf_path.with_extension(format!("conf.tmp.{}", std::process::id()));
    fs::write(&tmp, next.as_bytes()).map_err(|e| format!("写入失败: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, conf_path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("保存失败: {e}")
    })?;
    Ok(json!({
        "ok": true,
        "status": wifi_status(conf_path),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_80211_ies_and_ranks_psk_over_sae_only() {
        // Build SSID IE ("Office-5G") + RSNE with PSK (00:0f:ac:02)
        let mut ie_psk = vec![0x00, 9];
        ie_psk.extend_from_slice(b"Office-5G");
        ie_psk.extend_from_slice(&[
            0x30, 0x14, 0x01, 0x00, 0x00, 0x0f, 0xac, 0x04, 0x01, 0x00, 0x00, 0x0f, 0xac, 0x04,
            0x01, 0x00, 0x00, 0x0f, 0xac, 0x02, 0x00, 0x00,
        ]);
        let (ssid, rsn, wpa, psk, sae) = parse_80211_ies(&ie_psk);
        assert_eq!(ssid, "Office-5G");
        assert!(rsn && !wpa && psk && !sae);

        // Hidden zero-filled SSID must yield empty string
        let hidden = vec![0x00, 6, 0, 0, 0, 0, 0, 0];
        assert_eq!(parse_80211_ies(&hidden).0, "");

        let raw = vec![
            RawBss {
                ssid: "DualBand".into(),
                bssid: [1, 2, 3, 4, 5, 6],
                freq_mhz: 5180,
                signal_dbm: -45,
                cap_privacy: true,
                has_rsn: true,
                has_wpa: false,
                has_psk: false,
                has_sae: true,
                associated: false,
            },
            RawBss {
                ssid: "DualBand".into(),
                bssid: [1, 2, 3, 4, 5, 7],
                freq_mhz: 2437,
                signal_dbm: -58,
                cap_privacy: true,
                has_rsn: true,
                has_wpa: false,
                has_psk: true,
                has_sae: false,
                associated: false,
            },
            RawBss {
                ssid: "HomeAP".into(),
                bssid: [9, 9, 9, 9, 9, 9],
                freq_mhz: 5745,
                signal_dbm: -62,
                cap_privacy: true,
                has_rsn: true,
                has_wpa: false,
                has_psk: true,
                has_sae: false,
                associated: true,
            },
        ];
        let mut saved = HashSet::new();
        saved.insert("HomeAP".into());
        let list = dedup_and_rank_networks(&raw, &saved, None);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].ssid, "HomeAP");
        assert!(list[0].connected && list[0].saved);
        assert_eq!(list[0].signal_bars, 3);
        assert_eq!(list[1].ssid, "DualBand");
        assert!(!list[1].sae_only);
        assert_eq!(list[1].security, "WPA2");
    }

    #[test]
    fn validates_credentials_and_forgets_alt_without_touching_current() {
        assert!(validate_wifi_credentials("MyWiFi", "12345678").is_ok());
        assert!(validate_wifi_credentials("OpenWiFi", "").is_ok());
        assert!(validate_wifi_credentials("", "12345678").is_err());
        assert!(validate_wifi_credentials("MyWiFi", "short").is_err());
        assert!(validate_wifi_credentials("Bad\nSSID", "12345678").is_err());

        let conf = "ssid=MainNet\npsk=secret1234\nalt1_ssid=OldNet\nalt1_psk=oldpass123\n";
        let parsed = parse_wifi_conf(conf);
        assert_eq!(parsed.len(), 2);
        assert!(remove_saved_ssid_from_conf(conf, "MainNet").is_err());
        let next = remove_saved_ssid_from_conf(conf, "OldNet").unwrap();
        assert!(next.contains("ssid=MainNet"));
        assert!(!next.contains("OldNet"));
    }

    #[test]
    fn wifi_toggle_persists_disabled_flag_and_reflects_in_status() {
        let dir = std::env::temp_dir().join(format!("baize-wifi-toggle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let conf = dir.join("wifi.conf");
        let flag = dir.join("wifi.disabled");
        fs::write(&conf, "ssid=HomeNet\npsk=secret1234\n").unwrap();

        assert!(wifi_is_enabled(&flag));
        let st_on = wifi_status_with_flag(&conf, &flag);
        assert_eq!(st_on["enabled"], true);

        let off = settings_wifi_toggle(&conf, &flag, false).unwrap();
        assert_eq!(off["enabled"], false);
        assert_eq!(off["status"]["enabled"], false);
        assert_eq!(off["status"]["connected"], false);
        assert!(flag.exists());

        let on = settings_wifi_toggle(&conf, &flag, true).unwrap();
        assert_eq!(on["enabled"], true);
        assert_eq!(on["status"]["enabled"], true);
        assert!(!flag.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
