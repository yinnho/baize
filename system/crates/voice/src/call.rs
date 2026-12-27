//! Direct SIP voice calling subprocess manager (`aginx-call` + `/etc/aginx/call.conf`).

use std::process::Command;
use std::time::Instant;

use crate::exec::wlan0_ip;
use crate::protocol::CallEnd;

/// 刀5b（M48 刀5）：语音直拨。CLI 真身在 aginx-call 包（opt-in，缺包=
/// 干净的 CallEnd::Failed 地板话，同 agf 桥先例）；名录 /etc/aginx/call.conf。
const CALL_BIN: &str = "/var/bin/aginx-call";
const CALL_CONF: &str = "/etc/aginx/call.conf";
const CALL_LOG: &str = "/run/aginx-voice/call.log";

/// 通话子进程（刀5b）：spawn 后由主循环 try_wait 轮询，退出即按 stdout
/// 标记分类终局回喂。stdout 管道必须**后台排水**（刀5c 根因：tracing
/// 默认写 stdout，rvoip 每帧 INFO 洪流 ~0.6s 灌满 64KB 管道，子进程写
/// 日志一阻塞媒体线程就冻死——手机→对端断流在第 30 帧、进程僵而不死
/// 连 SIGINT 都收不进）。排水线程顺带把标记蓄进 out 供终局分类；
/// RUST_LOG=warn 把洪流压在源头。tracing 落 call.log。挂断=SIGINT
/// （子进程 tokio ctrl_c 臂=优雅 BYE）。
pub(crate) struct CallView {
    pub(crate) child: std::process::Child,
    pub(crate) out: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    pub(crate) target: String,
    pub(crate) since: Instant,
}

/// 名录查找（刀5b）：`name = sip:uri` 一行一目，# 注释；查名大小写
/// 不敏感（ASR 不保大小写还原）。None = 查无此人。
pub(crate) fn call_lookup(name: &str) -> Option<String> {
    let txt = std::fs::read_to_string(CALL_CONF).ok()?;
    let want = name.to_lowercase();
    txt.lines().find_map(|l| {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            return None;
        }
        let (k, v) = l.split_once('=')?;
        (k.trim().to_lowercase() == want)
            .then(|| v.trim().to_string())
            .filter(|v| !v.is_empty())
    })
}

/// spawn 拨出腿（刀5b章程：`aginx-call talk <uri>`）。AGINX_CALL_BIND
/// 钉本机 wlan0 IP——Config::local 把 127.0.0.1 烧进 local_ip/bind_addr/
/// local_uri，回环套接字连 LAN 对端都发不出去（刀3 收据）。
pub(crate) type CallSpawned = (std::process::Child, std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

pub(crate) fn call_spawn(uri: &str) -> Result<CallSpawned, String> {
    let bind = wlan0_ip().ok_or("wlan0 没地址")?;
    let log = std::fs::File::create(CALL_LOG).ok();
    let mut child = Command::new(CALL_BIN)
        .args(["talk", uri])
        .env("AGINX_CALL_BIND", &bind)
        .env("RUST_LOG", "warn")
        .stdout(std::process::Stdio::piped())
        .stderr(log.as_ref().and_then(|f| f.try_clone().ok()).map_or_else(
            std::process::Stdio::null,
            std::process::Stdio::from,
        ))
        .spawn()
        .map_err(|e| format!("aginx-call spawn: {e}"))?;
    // 排水线程：管道无人读则写满即冻（见 CallView 注释）。读到的字节
    // 蓄进共享缓冲——终局分类只认 `[aginx-call]` 标记，不怕混流。
    let out = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    if let Some(mut r) = child.stdout.take() {
        let sink = out.clone();
        std::thread::spawn(move || {
            use std::io::Read;
            let mut b = [0u8; 4096];
            loop {
                match r.read(&mut b) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => sink.lock().unwrap().extend_from_slice(&b[..n]),
                }
            }
        });
    }
    Ok((child, out))
}

/// 通话中音量键（上/下皆可，章程裁决）= 挂断：SIGINT → 子进程优雅 BYE。
/// 不 take——终局仍由主循环看到退出后统一分类回喂（Ctrl+C 路径 exit 0
/// + stdout 带 call up 标记 = Done）。
pub(crate) fn call_hangup(call: &mut Option<CallView>) {
    if let Some(cv) = call.as_mut() {
        eprintln!(
            "aginx-voice: call hangup (volume key), {} elapsed {:.0}s",
            cv.target,
            cv.since.elapsed().as_secs_f32()
        );
        unsafe { libc::kill(cv.child.id() as i32, libc::SIGINT) };
    }
}

/// 子进程退出后的终局分类（刀5b 三态）：stdout 带 `[aginx-call] call up`
/// = 接通过——exit 0 = 优雅结束（Done），非 0 = 桥断（Failed）；从未
/// 接通 = 15s 拨号窗尽/不可达（NoAnswer，窗内建在 call_and_wait）。
pub(crate) fn call_classify(cv: &mut CallView) -> CallEnd {
    let buf = String::from_utf8_lossy(&cv.out.lock().unwrap()).into_owned();
    let ok = cv.child.wait().map(|s| s.success()).unwrap_or(false);
    let up = buf.contains("[aginx-call] call up");
    eprintln!(
        "aginx-voice: call {} exited rc={} up={} {:.0}s",
        cv.target,
        if ok { 0 } else { 1 },
        up,
        cv.since.elapsed().as_secs_f32()
    );
    match (up, ok) {
        (true, true) => CallEnd::Done,
        (true, false) => CallEnd::Failed,
        _ => CallEnd::NoAnswer,
    }
}

