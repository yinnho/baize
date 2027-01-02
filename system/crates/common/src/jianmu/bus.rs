//! 建木单写者消息总线协议（Unix Domain Socket NDJSON JSON-RPC）与同步客户端。
//!
//! 架构契约（Stage 2）：
//! - `aginx-channels daemon` 监听 `/run/aginx-jianmu.sock`（可用 `BAIZE_JIANMU_SOCKET` 覆盖），
//!   成为 `/home/jianmu/` 账本的权威单写者与实时事件总线（维护单调递增 `bus_seq`）。
//! - `aginx-term`（壳展示层）、`aginx-dy`（抖音私信）、`aginx-gateway`（ACP）、`aginx-agent`
//!   优先通过本总线读写；在离线单测或守护尚未就绪的恢复窗口下，优雅降级至 Stage 1 `flock` 本地实现。

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{append_message_idempotent, JianmuMessage};

pub const DEFAULT_JIANMU_SOCKET: &str = "/run/aginx-jianmu.sock";
pub const BUS_ERR_HOME_MISMATCH: &str = "__home_mismatch__";

static REQ_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusRequest {
    pub id: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
    /// Caller's target home path so an isolated unit-test temp home never hits a live host daemon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusResponse {
    pub id: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BusEvent {
    pub seq: u64,
    pub kind: String,
    pub thread_id: String,
    pub ts: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BusStatus {
    pub seq: u64,
    pub unread_total: usize,
    #[serde(default)]
    pub latest_ext_id: String,
    #[serde(default)]
    pub latest_ext_ts: u64,
    #[serde(default)]
    pub latest_ext_thread: String,
    #[serde(default)]
    pub latest_ext_sender: String,
    #[serde(default)]
    pub latest_ext_preview: String,
}

pub fn default_jianmu_socket() -> PathBuf {
    std::env::var("BAIZE_JIANMU_SOCKET")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_JIANMU_SOCKET))
}

enum CallOutcome {
    Unavailable,
    Responded(Result<Value, String>),
}

fn call_internal(
    sock: &Path,
    home: Option<&Path>,
    method: &str,
    params: Value,
    timeout: Duration,
) -> CallOutcome {
    if !sock.exists() {
        return CallOutcome::Unavailable;
    }
    let Ok(mut stream) = UnixStream::connect(sock) else {
        return CallOutcome::Unavailable;
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let req = BusRequest {
        id: format!("jm_{}", REQ_SEQ.fetch_add(1, Ordering::Relaxed)),
        method: method.to_string(),
        params,
        home: home.map(|p| p.to_string_lossy().to_string()),
    };
    let mut line = match serde_json::to_string(&req) {
        Ok(s) => s,
        Err(e) => return CallOutcome::Responded(Err(format!("serialize bus req: {e}"))),
    };
    line.push('\n');
    if stream.write_all(line.as_bytes()).is_err() || stream.flush().is_err() {
        return CallOutcome::Unavailable;
    }

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    match reader.read_line(&mut resp_line) {
        Ok(0) => return CallOutcome::Unavailable,
        Ok(_) => {}
        Err(e) => return CallOutcome::Responded(Err(format!("jianmu bus read failed: {e}"))),
    }

    let resp: BusResponse = match serde_json::from_str(resp_line.trim()) {
        Ok(r) => r,
        Err(e) => return CallOutcome::Responded(Err(format!("invalid jianmu bus response: {e}"))),
    };
    if resp.ok {
        CallOutcome::Responded(Ok(resp.result.unwrap_or(Value::Null)))
    } else {
        let err = resp.error.unwrap_or_else(|| "jianmu bus error".to_string());
        if err == BUS_ERR_HOME_MISMATCH {
            CallOutcome::Unavailable
        } else {
            CallOutcome::Responded(Err(err))
        }
    }
}

/// Direct RPC call against an explicit bus socket (used in tests and dedicated clients).
pub fn call(
    sock: &Path,
    home: Option<&Path>,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Result<Value, String> {
    match call_internal(sock, home, method, params, timeout) {
        CallOutcome::Unavailable => Err(format!("jianmu bus unavailable at {}", sock.display())),
        CallOutcome::Responded(r) => r,
    }
}

/// Call the default bus socket if the daemon is running for `home`.
///
/// - Returns `None` ONLY when the bus daemon is offline / socket missing / serving a different home
///   (caller may safely fall back to Stage 1 local flock storage).
/// - Returns `Some(Ok(v))` or `Some(Err(e))` when the live bus daemon handled the request
///   (errors such as security policy denials MUST be propagated, never bypassed by fallback).
pub fn call_if_available(
    home: &Path,
    method: &str,
    params: Value,
    timeout: Duration,
) -> Option<Result<Value, String>> {
    let sock = default_jianmu_socket();
    match call_internal(&sock, Some(home), method, params, timeout) {
        CallOutcome::Unavailable => None,
        CallOutcome::Responded(r) => Some(r),
    }
}

/// Single-writer message ingestion helper used by external producers (`aginx-dy`, `aginx-gateway`,
/// `aginx-agent`): routes through `/run/aginx-jianmu.sock` (`jianmu_ingest`) when the bus daemon
/// is online so `bus_seq` updates immediately, falling back transparently to Stage 1 locked
/// `append_message_idempotent` when offline.
pub fn try_ingest_message(home: &Path, msg: &JianmuMessage) -> Result<bool, String> {
    if let Ok(val) = serde_json::to_value(msg)
        && let Some(res) = call_if_available(
            home,
            "jianmu_ingest",
            json!({ "message": val }),
            Duration::from_secs(5),
        )
    {
        return res.map(|v| v.get("inserted").and_then(|b| b.as_bool()).unwrap_or(true));
    }
    append_message_idempotent(home, msg)
}

/// Fast O(1) bus status probe for `aginx-term` unread badge & wake/chime detection.
pub fn query_bus_status(home: &Path) -> Option<BusStatus> {
    let res = call_if_available(
        home,
        "jianmu_bus_status",
        json!({}),
        Duration::from_millis(800),
    )?;
    let val = res.ok()?;
    serde_json::from_value::<BusStatus>(val).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn bus_client_handles_missing_socket_home_mismatch_and_live_roundtrip() {
        let dir = std::env::temp_dir().join(format!("baize-bus-client-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("jianmu.sock");

        // Negative 1: missing socket reports Unavailable
        assert!(call(&sock, Some(&dir), "jianmu_bus_status", json!({}), Duration::from_secs(1)).is_err());

        // Start a minimal mock UDS server returning 1 mismatch + 1 real response
        let listener = UnixListener::bind(&sock).unwrap();
        let server_home = dir.to_string_lossy().to_string();
        let handle = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut r = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                let req: BusRequest = serde_json::from_str(line.trim()).unwrap();
                let resp = if req.home.as_deref() != Some(server_home.as_str()) {
                    BusResponse {
                        id: req.id,
                        ok: false,
                        result: None,
                        error: Some(BUS_ERR_HOME_MISMATCH.into()),
                    }
                } else {
                    BusResponse {
                        id: req.id,
                        ok: true,
                        result: Some(json!({ "seq": 7, "unread_total": 2 })),
                        error: None,
                    }
                };
                let mut out = serde_json::to_string(&resp).unwrap();
                out.push('\n');
                stream.write_all(out.as_bytes()).unwrap();
            }
        });

        // Negative 2: home mismatch yields Unavailable (never leaks cross-home state)
        let other_home = dir.join("other");
        assert!(matches!(
            call_internal(&sock, Some(&other_home), "jianmu_bus_status", json!({}), Duration::from_secs(2)),
            CallOutcome::Unavailable
        ));

        // Positive: matching home returns structured payload cleanly
        let ok = call(&sock, Some(&dir), "jianmu_bus_status", json!({}), Duration::from_secs(2)).unwrap();
        assert_eq!(ok["seq"], 7);
        assert_eq!(ok["unread_total"], 2);

        handle.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
