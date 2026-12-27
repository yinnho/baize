//! System executors for `aginx-voice`: `aginx-agent` UDS chat + TTS markdown sanitizer,
//! avatar roster routing, Wi-Fi join/persistence, pair apply, boot-network watcher, and status text.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::audio;
use crate::face;
use crate::protocol::NetState;

const JOIN_BUDGET_SECS: u32 = 90;
/// 母体一轮（真 brain，含工具往返）的等待预算——超了杀掉落地板话。
const FRONT_BUDGET_SECS: u32 = 90;

/// 前台模式开关：VOICED_FRONT=新前台路由器路径（aginx）→ 开。
/// 只认这个 env，不猜 PATH——试跑期路由器在隔离树里，路径是显式合同。
pub(crate) fn front_bin() -> Option<String> {
    match std::env::var("VOICED_FRONT") {
        Ok(v) if !v.trim().is_empty() => Some(v),
        _ => None,
    }
}

/// L1 原生 Agent UDS：显式 VOICED_AGENT_SOCK（存在即用）> 默认 /run/aginx-agent.sock（存在即用）。
pub(crate) fn agent_sock() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("VOICED_AGENT_SOCK") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.exists() {
                return Some(p);
            }
        }
    }
    let def = PathBuf::from(baize_common::DEFAULT_AGENT_SOCKET);
    if def.exists() {
        Some(def)
    } else {
        None
    }
}


// ---- #282 开机等网（网络是最后一步）--------------------------------------
// bootcard 已改盯 phase-1 `done` 退场（光标不等网），等网的故事搬到这里：
// 光标面上「正在联网…」打字行 → boot.state `internet ok` → 问候上脸。
// 问候 = status_text() 状态行（09-10 定稿，剧场话术退役）：开机第一句话
// 就是机器的真实状态，与查询「状态」同一句话。
// 只显示、不出声���不自己连网（net-bringup phase 2 / net-watch 是写者）。
// 跑在主循环 200ms 节拍里（内部 5s 轮询门），无线程无阻塞。
const BOOT_STATE: &str = "/run/boot.state";
/// 轮询间隔：boot.state phase 2 每步落行，5s 粒度足够。
const BOOT_NET_POLL: Duration = Duration::from_secs(5);
/// 等网窗口：超过即静默退役（红警面接着讲无网的故事，等待行留着不撤）。
const BOOT_NET_WATCH: Duration = Duration::from_secs(300);
/// 只在开机窗内布防：中午 svc 重启不问候——问候是开机的事，不是重启的事。
const BOOT_NET_UPTIME_GATE_SECS: f64 = 180.0;
/// 未配对机不布防（无 wifi.conf）：它的路是配对面，不是等网。
const WIFI_CONF: &str = "/etc/wifi.conf";
const BOOT_NET_WAITING: &str = "正在联网…";

pub(crate) struct BootNet {
    /// 我们放上的等待行（所有权判据：还等于它才是我们的台）。
    mine: Option<&'static str>,
    armed_at: Instant,
    last_poll: Instant,
}

fn boot_state_has_internet() -> bool {
    // 行形如 `internet ok www.baidu.com`；run/fail/缺行都算未通。
    std::fs::read_to_string(BOOT_STATE)
        .map(|s| s.lines().any(|l| l.trim_start().starts_with("internet ok")))
        .unwrap_or(false)
}

fn uptime_secs() -> f64 {
    // 读不到（非 Linux host 测试）按超窗处理——不布防。
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|t| t.parse().ok()))
        .unwrap_or(f64::MAX)
}

/// daemon 启动时布防。三道门：开机窗（uptime ≤180s）、已配对（wifi.conf
/// 在）、网未通（已通就直接问候，不占台）。voice 由 svc 拉起 ~35s uptime，
/// 正常开机两道门都过；face::write 在此窗内安全——站立结果页与等待行
/// 互斥（任何 Chat 回合先 set_line(transcript) 破所有权）。
pub(crate) fn boot_net_arm() -> BootNet {
    let idle = || BootNet {
        mine: None,
        armed_at: Instant::now(),
        last_poll: Instant::now(),
    };
    if uptime_secs() > BOOT_NET_UPTIME_GATE_SECS || !std::path::Path::new(WIFI_CONF).exists() {
        return idle();
    }
    if boot_state_has_internet() {
        let greet = status_text();
        face::set_line(Some(&greet));
        face::write(false);
        eprintln!("aginx-voice: boot net up before voice — greeted");
        return idle();
    }
    face::set_line(Some(BOOT_NET_WAITING));
    face::write(false);
    eprintln!("aginx-voice: boot net watching");
    BootNet {
        mine: Some(BOOT_NET_WAITING),
        armed_at: Instant::now(),
        last_poll: Instant::now(),
    }
}

/// 主循环每拍调用。三路静默退出：行易主（用户说话/一次性进程改了面）→
/// 退役；窗口尽（300s）→ 退役；internet ok → 问候上脸后退役。
pub(crate) fn boot_net_tick(bn: &mut BootNet) {
    let Some(mine) = bn.mine else { return };
    if face::current_line().as_deref() != Some(mine) {
        bn.mine = None;
        eprintln!("aginx-voice: boot net line taken — retire");
        return;
    }
    if bn.armed_at.elapsed() >= BOOT_NET_WATCH {
        bn.mine = None;
        eprintln!("aginx-voice: boot net window over — no greet");
        return;
    }
    if bn.last_poll.elapsed() < BOOT_NET_POLL {
        return;
    }
    bn.last_poll = Instant::now();
    if boot_state_has_internet() {
        // 跨进程护栏：--inject 一次性进程写的是面文件、改不到本进程静态量
        // ——问候覆盖前再读一次面，等待行不在了就放弃（不clobber别人的台）。
        if !face::read().is_some_and(|f| f.contains(mine)) {
            bn.mine = None;
            eprintln!("aginx-voice: boot net line taken — retire");
            return;
        }
        let greet = status_text();
        face::set_line(Some(&greet));
        face::write(false);
        bn.mine = None;
        eprintln!("aginx-voice: boot net up — greeted");
    }
}


// ---------------- 执行件 ----------------

/// 自由文本 → 母体/新前台（N2②）。spawn VOICED_FRONT 的路由器
/// （`aginx agent send`——不带名字=住当前光标），成功 stdout 就是回复
/// 文本；挂死有预算（wait_limited kill）。AGINX_SOCK 由环境继承。
/// 花名册点名（v4③ v0，D11）：助理=workflows 目录（母体迁移后新几何，
/// FS.md），目录即注册——voice 读与 server 同一优先级表（AGINX_HOME >
/// AGINX_CARRIER_HOME > /home，母体 types config.rs home_dir 同源；不走
/// HOME 推导——voice 的 HOME 与 term 一样不作数）。transcript 含助理名
/// 子串 = 显式点名，不命中不点名落母体（母体 resolve_send 不点名臂自己
/// 派活，#285）。字典序取首个命中；ASR 转写不保证名字还原，v0 宁落母体
/// 不误投。
fn roster_hit_in(root: &std::path::Path, text: &str) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.into_iter().find(|n| text.contains(n.as_str()))
}

pub(crate) fn roster_hit(text: &str) -> Option<String> {
    roster_hit_in(&baize_common::home_dir().join("workflows"), text)
}

/// 直连 L1 系统原生 Agent UDS（/run/aginx-agent.sock，JSON-RPC 2.0 NDJSON，复用 baize-common）。
fn chat_agent_uds(sock: &std::path::Path, text: &str, conv: &str) -> Result<String, String> {
    let res = baize_common::send_agent_prompt(
        sock,
        "system",
        conv,
        text,
        Duration::from_secs(FRONT_BUDGET_SECS as u64),
        |_| {},
    )?;
    let reply = res.reply.trim().to_string();
    if reply.is_empty() {
        return Err("agent empty reply".into());
    }
    Ok(reply)
}

/// 清理 Markdown、十六进制色码（如 `#f59e0b`）与配置键名，转为自然顺耳的 TTS 播报文本（≤180 字）。
pub(crate) fn clean_for_tts(raw: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || trimmed.is_empty() {
            continue;
        }
        let stripped = trimmed
            .trim_start_matches('#')
            .trim_start_matches('-')
            .trim_start_matches('*')
            .trim_start_matches('>')
            .trim_start_matches('•')
            .trim();
        if stripped.is_empty() {
            continue;
        }
        // 去掉 `#RRGGBB` / `#RGB` 色码与 `style=xxx` 等内联配置片段
        let no_hex = strip_hex_and_kv(stripped);
        let mut line_clean = String::with_capacity(no_hex.len());
        let mut prev_space = false;
        for ch in no_hex.chars() {
            if matches!(ch, '*' | '`' | '_' | '~' | '[' | ']' | '|') {
                continue;
            }
            if ch == '→' {
                line_clean.push('到');
                prev_space = false;
                continue;
            }
            if ch.is_whitespace() {
                if !prev_space && !line_clean.is_empty() {
                    line_clean.push(' ');
                    prev_space = true;
                }
            } else {
                line_clean.push(ch);
                prev_space = false;
            }
        }
        let line_clean = line_clean.trim().trim_matches('/');
        if line_clean.is_empty() {
            continue;
        }
        if !out.is_empty() {
            let ends_punct = out
                .chars()
                .last()
                .is_some_and(|c| matches!(c, '。' | '！' | '？' | '；' | '，' | '.' | '!' | '?'));
            if !ends_punct {
                out.push('。');
            }
        }
        out.push_str(line_clean);
    }

    const MAX_CHARS: usize = 180;
    let chars: Vec<char> = out.chars().collect();
    if chars.len() <= MAX_CHARS {
        return out;
    }
    // 优先在 60..=MAX_CHARS 之间找最后一个完整句末标点
    let cut = (60..=MAX_CHARS)
        .rev()
        .find(|&i| matches!(chars[i - 1], '。' | '！' | '？' | '；' | '.' | '!' | '?'))
        .unwrap_or(MAX_CHARS);
    chars[..cut].iter().collect()
}

fn strip_hex_and_kv(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut res = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '#' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_ascii_hexdigit() {
                j += 1;
            }
            let hex_len = j - (i + 1);
            if hex_len == 3 || hex_len == 6 || hex_len == 8 {
                i = j;
                // 跳过两个色码之间紧跟的斜杠，如 `#f59e0b/#ea580c`
                if i < chars.len() && chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '#' {
                    i += 1;
                }
                continue;
            }
        }
        res.push(chars[i]);
        i += 1;
    }
    res
}

pub(crate) fn chat_front(text: &str, name: Option<&str>) -> Result<String, String> {
    if let Some(sock) = agent_sock() {
        let conv = match name {
            Some("system") | None => "phone",
            Some(other) => other,
        };
        return chat_agent_uds(&sock, text, conv);
    }
    let bin = front_bin().ok_or_else(|| "VOICED_FRONT not set".to_string())?;
    let mut args: Vec<&str> = vec!["agent", "send"];
    if let Some(n) = name {
        args.push(n);
    }
    args.push(text);
    let mut child = Command::new(&bin)
        .args(&args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn {bin}: {e}"))?;
    audio::wait_limited(&mut child, FRONT_BUDGET_SECS)
        .map_err(|e| format!("front {e}"))?;
    let out = child.wait().map_err(|e| e.to_string())?;
    let mut stdout = String::new();
    if let Some(mut r) = child.stdout.take() {
        use std::io::Read;
        let _ = r.read_to_string(&mut stdout);
    }
    let reply = stdout.trim().to_string();
    if !out.success() {
        return Err(format!("exit {}", out.code().unwrap_or(-1)));
    }
    if reply.is_empty() {
        return Err("empty reply".into());
    }
    Ok(reply)
}

/// Act::NetConnect 判定（命令优先 2026-09-06）：有 IP=Up；无 IP 先试
/// /etc/wifi.conf 记忆（net-bringup 同形 KEY=VALUE），连上=Up、连不上=
/// ConfFail；没记录=NoConf。ConfFail/NoConf 由协议接 Act::Eye——机器自
/// 己把下一步走完，人只管对准码。
pub(crate) fn net_check() -> NetState {
    if wlan0_ip().is_some() {
        return NetState::Up;
    }
    match read_wifi_conf() {
        Some((ssid, psk)) => match join_wifi(&ssid, &psk) {
            Ok(_) => NetState::Up,
            Err(e) => {
                eprintln!("aginx-voice: conf join {ssid}: {e}");
                NetState::ConfFail
            }
        },
        None => NetState::NoConf,
    }
}

/// wlan0 的 IPv4（回环除外）。None = 没网。剥 CIDR 后缀（设备 ip 输出
/// `inet 192.168.3.93/24`——带着 /24 会让 AGINX_CALL_BIND 的 IpAddr
/// 解析炸，刀5c 预检收据）。
pub(crate) fn wlan0_ip() -> Option<String> {
    let out = Command::new("ip")
        .args(["-4", "addr", "show", "wlan0"])
        .output()
        .ok()?;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(rest) = line.trim().strip_prefix("inet ") {
            if let Some(ip) = rest.split_whitespace().next() {
                let ip = ip.split('/').next().unwrap_or(ip);
                if ip != "127.0.0.1" {
                    return Some(ip.to_string());
                }
            }
        }
    }
    None
}

/// /etc/wifi.conf 读取（net-bringup 同形：ssid=/psk=，容忍 CR）。None =
/// 没有身份记录。
fn read_wifi_conf() -> Option<(String, String)> {
    let txt = std::fs::read_to_string("/etc/wifi.conf").ok()?;
    let mut ssid = None;
    let mut psk = String::new();
    for line in txt.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(v) = line.strip_prefix("ssid=") {
            ssid = Some(v.to_string());
        } else if let Some(v) = line.strip_prefix("psk=") {
            psk = v.to_string();
        }
    }
    Some((ssid?, psk))
}

/// Act::PairApply（M42c 一眼自举的机器侧全流程）委外 `/var/bin/aginx-pair
/// apply`（C3；刀F 起包面）：payload 一行进 stdin——argv 恒两词，psk/三键永不进
/// /proc/*/cmdline。join+IP 轮询+落 wifi.conf、env 三键合并、快速校时、
/// internet 探测、母体两单元 restart-ready、boot.state 网四行定点刷新全
/// 在那一侧；汇总行（stdout 首行）回来作报告话。秘密只进 env 文件
/// （0600），两侧日志都永不记值。预算 240s（join 90s + ntpd 20s + 两单元
/// 各 10s ready，余量给首启冷路）。**不重启 aginx-voice**——重启=自杀，
/// 本地语音离线路径不依赖 env，下次 boot 自然带上。
const PAIR_APPLY_BUDGET_SECS: u32 = 240;

pub(crate) fn pair_apply(bundle: &aginx_qr::PairBundle) -> Result<String, String> {
    use std::io::Write as _;
    let mut child = Command::new("/var/bin/aginx-pair")
        .arg("apply")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("aginx-pair spawn: {e}"))?;
    {
        let mut si = child.stdin.take().ok_or("aginx-pair stdin")?;
        si.write_all(format!("{}\n", bundle.payload()).as_bytes())
            .map_err(|e| format!("aginx-pair stdin: {e}"))?;
        // 块结束 drop 写端 —— apply 读到 EOF 收行
    }
    audio::wait_limited(&mut child, PAIR_APPLY_BUDGET_SECS)
        .map_err(|e| format!("aginx-pair {e}"))?;
    // 汇总行短（≤一屏行），pipe 缓冲装得下；子已退，读到 EOF 即回
    let out = child
        .wait_with_output()
        .map_err(|e| format!("aginx-pair read: {e}"))?;
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if line.is_empty() {
        return Err("aginx-pair 没给汇总行".into());
    }
    Ok(line)
}


/// net-join wlan0 ssid（PSK 走 AGINX_WIFI_PSK env，#467：argv 全局可读），
/// 然后读 wlan0 的 IPv4。
/// net-join 只装钥匙；租约靠 udhcpc（net-bringup/net-rejoin 同款分法，
/// 2026-09-09 蛋首配收据：关联成而 IP 永不来——voice 旧路是被 net-watch
/// 的 net-rejoin 兜住的）。地址已在（开机路径跑过 udhcpc）就跳过。
pub(crate) fn join_wifi(ssid: &str, psk: &str) -> Result<String, String> {
    let mut child = Command::new("/usr/bin/aginx-net-join")
        .args(["wlan0", ssid])
        .env("AGINX_WIFI_PSK", psk)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn: {e}"))?;
    audio::wait_limited(&mut child, JOIN_BUDGET_SECS).map_err(|e| format!("wifi-join {e}"))?;
    // 租约腿（net-bringup 同款参数）；地址已在就跳过，幂等不重试。
    if wlan0_ip().is_none() {
        let mut dhcp = Command::new("/bin/udhcpc")
            .args(["-i", "wlan0", "-n", "-q", "-t", "10", "-T", "3"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("udhcpc spawn: {e}"))?;
        audio::wait_limited(&mut dhcp, 40).map_err(|e| format!("udhcpc {e}"))?;
    }
    // dhcp 在 wifi-join 里；地址落不落直接看
    for _ in 0..10 {
        if let Some(ip) = wlan0_ip() {
            persist_wifi(ssid, psk);
            return Ok(ip);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err("没拿到地址".into())
}

/// 连上网后落 /etc/wifi.conf（M42g③）：0600、`ssid=`/`psk=` KEY=VALUE——
/// 开机 net-bringup 与 net-watch 自愈都读它。语音序数/拼读、WIFI: 码、
/// 眼取景三条连网路从此持久，重启不丢网。**失败不写**：坏密钥不落盘
/// （wizard 撤回语义）；同网重连写同值幂等。
/// #64 回退表：换值不覆写——altN_* 表与注释保留、旧当前网降级进表
/// （wificonf::rewrite；读方=net-rejoin 回退腿，格式契约三处同源）。
fn persist_wifi(ssid: &str, psk: &str) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let existing = std::fs::read_to_string("/etc/wifi.conf").unwrap_or_default();
    let conf = wificonf::rewrite(&existing, ssid, psk);
    let tmp = "/etc/wifi.conf.tmp";
    let ok = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(tmp)
        .and_then(|mut f| f.write_all(conf.as_bytes()))
        .is_ok();
    if ok {
        let _ = std::fs::rename(tmp, "/etc/wifi.conf");
    } else {
        eprintln!("aginx-voice: persist wifi.conf failed");
    }
}

/// 状态一句话：时间 + 电池 + 网络。
pub(crate) fn status_text() -> String {
    let p = hwd::load_or_exit();
    let time = Command::new("date")
        .arg("+%H %M")
        // 钟面真源是 ntpd 校的 UTC；显示时区从设备档案带进 date 的 env
        // （bionic busybox 只认 POSIX TZ 串——无 tzdata，/etc/localtime
        // 也不读，09-10 设备活体收据）。
        .env("TZ", &p.tz)
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| {
            // 按整数解析自然去前导零（TTS 会把 0 也念出来）。字符串修剪法
            // 在 00 点会连吞两位（"00点45分"→"点45分"，09-10 立案次日修）。
            let mut it = s.split_whitespace();
            let h: u32 = it.next()?.parse().ok()?;
            let m: u32 = it.next()?.parse().ok()?;
            Some(format!("{h}点{m}分"))
        })
        .unwrap_or_default();
    // 只报连没连——IP 逐位念出来又长又难听（数字展开还多 10s 合成+播放）
    let net = if wlan0_ip().is_some() { "网已连" } else { "没联网" };
    match hwd::battery_pct(&p.paths.power_supply) {
        Some(bat) => format!("{time}，电池{bat}%，{net}。"),
        None => format!("{time}，{net}。"),
    }
}


#[cfg(test)]
mod roster_tests {
    use super::{chat_agent_uds, clean_for_tts, roster_hit_in};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    #[test]
    fn roster_hit_matches_substring_sorted_first_dirs_only() {
        let d = std::env::temp_dir().join(format!("aginx-roster-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("小喜")).unwrap();
        std::fs::create_dir_all(d.join("阿福")).unwrap();
        std::fs::write(d.join("zzz-not-avatar"), b"").unwrap();
        // 子串命中
        assert_eq!(roster_hit_in(&d, "帮小喜看看天气"), Some("小喜".into()));
        // 双命中 → 字典序首个（小 U+5C0F < 阿 U+963F）
        assert_eq!(roster_hit_in(&d, "小喜和阿福都在吗"), Some("小喜".into()));
        // 不命中 → None（落母体）
        assert_eq!(roster_hit_in(&d, "今天天气怎么样"), None);
        // 文件不是化身（目录即注册）
        assert_eq!(roster_hit_in(&d, "读一下 zzz-not-avatar"), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn clean_for_tts_strips_markdown_and_caps_cleanly() {
        let md = "## **晨报摘要**\n- `机身`：全绿。\n```sh\necho skip\n```\n- **太史公**：大纲已定。";
        let out = clean_for_tts(md);
        assert_eq!(out, "晨报摘要。机身：全绿。太史公：大纲已定。");

        let zen = "已入**禅意大师**形态：琥珀暖色 #f59e0b/#ea580c，兽球 compact→sm，大时钟已就绪。";
        let zen_out = clean_for_tts(zen);
        assert!(!zen_out.contains("#f59e0b"));
        assert!(!zen_out.contains("#ea580c"));
        assert!(!zen_out.contains('→'));
        assert!(zen_out.contains("大时钟已就绪"));

        let long = format!("{}。{}", "白泽测试".repeat(30), "尾部追加".repeat(30));
        let capped = clean_for_tts(&long);
        assert!(capped.chars().count() <= 180);
        assert!(capped.ends_with('。'));
    }

    #[test]
    fn agent_uds_chat_roundtrip_and_closed_socket_error() {
        let dir = std::env::temp_dir().join(format!("aginx-voice-uds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("agent.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let srv = std::thread::spawn(move || {
            // Positive turn: stream event then final reply
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let req: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert_eq!(req["method"], "prompt");
            assert_eq!(req["params"]["conversation"], "phone");
            writeln!(s, r#"{{"jsonrpc":"2.0","method":"agent/event","params":{{"event":"chunk","text":"已切"}}}}"#).unwrap();
            writeln!(s, r#"{{"jsonrpc":"2.0","id":1,"result":{{"reply":"已切换禅意时钟"}}}}"#).unwrap();
            s.flush().unwrap();

            // Negative turn: consume request then close before result
            let (s2, _) = listener.accept().unwrap();
            let mut r2 = BufReader::new(s2);
            let mut req2 = String::new();
            let _ = r2.read_line(&mut req2);
            drop(r2);
        });

        let ok = chat_agent_uds(&sock, "切禅意时钟", "phone").unwrap();
        assert_eq!(ok, "已切换禅意时钟");

        let err = chat_agent_uds(&sock, "再试一次", "phone").unwrap_err();
        assert!(err.contains("关闭"));

        srv.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
