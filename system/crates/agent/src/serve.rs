//! Local Unix Domain Socket NDJSON daemon (`aginx-agent serve`) and client.
//!
//! Unified backend for Phone Shell, Terminal Shell, and `aginx-channels`
//! (NATIVE-AGENT.md §1 & SHELL.md §5). Streams `agent/event` notifications
//! in real time as tokens and tool statuses arrive.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::mpsc;

use crate::brain::{BrainClient, BrainConfig};
use crate::loop_runner::{run_turn, AgentEvent};
use crate::research::PreemptSignal;
use crate::session::SessionStore;
use crate::workspace::Workspace;

pub const DEFAULT_SOCKET_PATH: &str = "/run/aginx-agent.sock";

/// Per-`(agent_id, conversation)` async mutex registry so two concurrent UDS prompts
/// targeting the same conversation serialize cleanly (preventing `last_seq` collisions,
/// interleaved `log.jsonl` turns, and `state.json.tmp` rename races) while distinct
/// conversations remain fully concurrent.
type ConvMutexMap = HashMap<(String, String), Arc<tokio::sync::Mutex<()>>>;

#[derive(Clone, Default)]
struct SessionLocks {
    inner: Arc<Mutex<ConvMutexMap>>,
}

impl SessionLocks {
    fn lock_for(&self, agent_id: &str, conv: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut map = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let key = (agent_id.to_string(), conv.to_string());
        map.entry(key)
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }
}

pub async fn run_server(
    socket_path: &Path,
    home_dir: PathBuf,
    brain_cfg: BrainConfig,
) -> Result<()> {
    if socket_path.exists() {
        let _ = std::fs::remove_file(socket_path);
    }
    if let Some(parent) = socket_path.parent()
        && !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }

    let listener = UnixListener::bind(socket_path)
        .with_context(|| format!("failed to bind UDS {}", socket_path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600));
    }
    let brain = BrainClient::new(brain_cfg)?;
    let preempt = PreemptSignal::new();
    let session_locks = SessionLocks::default();
    tracing::info!("aginx-agent serve listening on {}", socket_path.display());

    loop {
        let (stream, _) = listener.accept().await?;
        let home = home_dir.clone();
        let brain = brain.clone();
        let preempt = preempt.clone();
        let locks = session_locks.clone();
        tokio::spawn(async move {
            if let Err(e) = handle_client(stream, home, brain, preempt, locks).await {
                tracing::warn!("client connection error: {e}");
            }
        });
    }
}

async fn handle_client(
    stream: UnixStream,
    home_dir: PathBuf,
    brain: BrainClient,
    preempt: PreemptSignal,
    session_locks: SessionLocks,
) -> Result<()> {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                send_json(&mut writer, &json!({"error": format!("bad json: {e}")})).await?;
                continue;
            }
        };

        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        match method {
            "initialize" => {
                let shell_mode = hwd::from_path(&hwd::default_path())
                    .map(|d| d.capabilities().shell_mode.as_str().to_string())
                    .unwrap_or_else(|_| "terminal".to_string());
                send_json(
                    &mut writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "name": "aginx-agent",
                            "version": env!("CARGO_PKG_VERSION"),
                            "shell_mode": shell_mode,
                        }
                    }),
                )
                .await?;
            }
            "ping" | "status" => {
                send_json(
                    &mut writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "ok": true }
                    }),
                )
                .await?;
            }
            "prompt" => {
                // Foreground prompt immediately preempts any idle background research/evolve.
                let _fg_guard = preempt.enter_foreground();
                let agent_id = params
                    .get("agent")
                    .and_then(|v| v.as_str())
                    .unwrap_or("system")
                    .to_string();
                let conv = params
                    .get("conversation")
                    .or_else(|| params.get("sessionId"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("local")
                    .to_string();
                let message = params
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let (tx, mut rx) = mpsc::unbounded_channel::<AgentEvent>();
                let home_clone = home_dir.clone();
                let brain_clone = brain.clone();
                let agent_clone = agent_id.clone();
                let conv_clone = conv.clone();
                let conv_lock = session_locks.lock_for(&agent_id, &conv);

                let turn_handle = tokio::spawn(async move {
                    let _session_guard = conv_lock.lock().await;
                    let ws = Workspace::load(&home_clone, &agent_clone).with_conversation(&conv_clone);
                    let mut session = SessionStore::open(&home_clone, &agent_clone, &conv_clone)?;
                    run_turn(&brain_clone, &ws, &mut session, &message, |ev| {
                        let _ = tx.send(ev);
                    })
                    .await
                });

                // Stream events live to the client while run_turn is executing.
                while let Some(ev) = rx.recv().await {
                    send_json(
                        &mut writer,
                        &json!({
                            "jsonrpc": "2.0",
                            "method": "agent/event",
                            "params": ev,
                        }),
                    )
                    .await?;
                }

                match turn_handle.await {
                    Ok(Ok(res)) => {
                        send_json(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "reply": res.reply,
                                    "stopReason": res.stop_reason,
                                    "sessionId": conv,
                                    "steps": res.steps,
                                    "uiReloaded": res.ui_reloaded,
                                }
                            }),
                        )
                        .await?;
                    }
                    Ok(Err(e)) => {
                        send_json(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "error": { "code": -32000, "message": e.to_string() }
                            }),
                        )
                        .await?;
                    }
                    Err(e) => {
                        send_json(
                            &mut writer,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "error": { "code": -32001, "message": format!("task join error: {e}") }
                            }),
                        )
                        .await?;
                    }
                }
            }
            other => {
                send_json(
                    &mut writer,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32601, "message": format!("unknown method: {other}") }
                    }),
                )
                .await?;
            }
        }
    }
    Ok(())
}

async fn send_json(writer: &mut tokio::net::unix::OwnedWriteHalf, val: &Value) -> Result<()> {
    let mut s = serde_json::to_string(val)?;
    s.push('\n');
    writer.write_all(s.as_bytes()).await?;
    writer.flush().await?;
    Ok(())
}

/// Lightweight UDS client consumed by Terminal Shell and Phone Shell.
pub struct UdsClient {
    reader: BufReader<tokio::net::unix::OwnedReadHalf>,
    writer: tokio::net::unix::OwnedWriteHalf,
    next_id: u64,
}

#[derive(Debug, Clone)]
pub struct PromptSummary {
    pub reply: String,
    pub stop_reason: String,
    pub steps: usize,
    pub ui_reloaded: bool,
}

impl UdsClient {
    pub async fn connect(socket_path: &Path) -> Result<Self> {
        let stream = UnixStream::connect(socket_path)
            .await
            .with_context(|| format!("failed to connect to {}", socket_path.display()))?;
        let (r, w) = stream.into_split();
        Ok(Self {
            reader: BufReader::new(r),
            writer: w,
            next_id: 1,
        })
    }

    pub async fn initialize(&mut self) -> Result<Value> {
        let id = self.alloc_id();
        send_json(
            &mut self.writer,
            &json!({ "jsonrpc": "2.0", "id": id, "method": "initialize", "params": {} }),
        )
        .await?;
        let line = self.read_line().await?;
        let v: Value = serde_json::from_str(&line)?;
        Ok(v["result"].clone())
    }

    pub async fn prompt<F>(
        &mut self,
        agent: &str,
        conv: &str,
        message: &str,
        mut on_event: F,
    ) -> Result<PromptSummary>
    where
        F: FnMut(&Value),
    {
        let id = self.alloc_id();
        send_json(
            &mut self.writer,
            &json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "prompt",
                "params": {
                    "agent": agent,
                    "conversation": conv,
                    "message": message,
                }
            }),
        )
        .await?;

        loop {
            let line = self.read_line().await?;
            let v: Value = serde_json::from_str(&line)?;
            if v.get("method").and_then(|m| m.as_str()) == Some("agent/event") {
                if let Some(params) = v.get("params") {
                    on_event(params);
                }
                continue;
            }
            if let Some(err) = v.get("error") {
                return Err(anyhow!(
                    "{}",
                    err.get("message")
                        .and_then(|m| m.as_str())
                        .unwrap_or("daemon error")
                ));
            }
            if let Some(res) = v.get("result") {
                return Ok(PromptSummary {
                    reply: res["reply"].as_str().unwrap_or("").to_string(),
                    stop_reason: res["stopReason"].as_str().unwrap_or("end_turn").to_string(),
                    steps: res["steps"].as_u64().unwrap_or(0) as usize,
                    ui_reloaded: res["uiReloaded"].as_bool().unwrap_or(false),
                });
            }
        }
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    async fn read_line(&mut self) -> Result<String> {
        let mut line = String::new();
        let n = self.reader.read_line(&mut line).await?;
        if n == 0 {
            return Err(anyhow!("daemon closed connection"));
        }
        Ok(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[tokio::test]
    async fn session_locks_serialize_same_conv_and_allow_parallel_distinct_convs() {
        let locks = SessionLocks::default();

        // Positive: two concurrent tasks on the SAME (agent, conv) must never overlap
        let active = Arc::new(AtomicUsize::new(0));
        let max_seen = Arc::new(AtomicUsize::new(0));
        let l1 = locks.lock_for("system", "phone");
        let l2 = locks.lock_for("system", "phone");
        assert!(Arc::ptr_eq(&l1, &l2));

        let (a1, m1) = (active.clone(), max_seen.clone());
        let t1 = tokio::spawn(async move {
            let _g = l1.lock().await;
            let cur = a1.fetch_add(1, Ordering::SeqCst) + 1;
            m1.fetch_max(cur, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(30)).await;
            a1.fetch_sub(1, Ordering::SeqCst);
        });
        let (a2, m2) = (active.clone(), max_seen.clone());
        let t2 = tokio::spawn(async move {
            let _g = l2.lock().await;
            let cur = a2.fetch_add(1, Ordering::SeqCst) + 1;
            m2.fetch_max(cur, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(30)).await;
            a2.fetch_sub(1, Ordering::SeqCst);
        });
        let _ = tokio::join!(t1, t2);
        assert_eq!(
            max_seen.load(Ordering::SeqCst),
            1,
            "same conversation must serialize strictly"
        );

        // Negative (non-blocking isolation): distinct conversations get independent locks
        let la = locks.lock_for("system", "phone");
        let lb = locks.lock_for("system", "weixin:alice");
        assert!(!Arc::ptr_eq(&la, &lb));
        let _ga = la.lock().await;
        assert!(
            lb.try_lock().is_ok(),
            "distinct conversation must not be blocked by another conversation's lock"
        );
    }
}
