use std::time::Duration;

use aginx_agent::brain::{BrainClient, BrainConfig, SseAccumulator, ToolCall, ToolCallFunction};
use aginx_agent::loop_runner::{run_turn, AgentEvent};
use aginx_agent::session::{redact_secrets, SessionEntry, SessionStore};
use aginx_agent::tools::{execute_tool, resolve_sandboxed_path};
use aginx_agent::workspace::Workspace;
use serde_json::json;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Positive + Negative: default model tag must be `opus`, never `auto`.
#[test]
fn default_model_tag_is_opus_not_auto() {
    assert_eq!(aginx_agent::brain::DEFAULT_MODEL_TAG, "opus");
    assert_ne!(aginx_agent::brain::DEFAULT_MODEL_TAG, "auto");
}

/// Positive: splitting multi-byte UTF-8 CJK characters across TCP chunks must never produce U+FFFD.
#[test]
fn sse_byte_buffering_preserves_split_cjk() {
    let mut acc = SseAccumulator::default();
    let payload = "data: {\"choices\":[{\"delta\":{\"content\":\"白泽三代\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
    let raw = payload.as_bytes();

    // Feed 1 byte at a time — guarantees every 3-byte Chinese character is split across chunks.
    let mut streamed = String::new();
    for b in raw {
        acc.push_bytes(&[*b], |s| streamed.push_str(s)).unwrap();
    }
    let resp = acc.finish(|s| streamed.push_str(s)).unwrap();
    assert_eq!(streamed, "白泽三代");
    assert_eq!(resp.content, "白泽三代");
    assert!(!resp.content.contains('\u{FFFD}'));
    assert!(acc.is_done());
}

/// Positive: tool_calls accumulation handles both incremental deltas and full-prefix resends.
#[test]
fn sse_tool_calls_supports_incremental_and_prefix_resend() {
    let mut acc = SseAccumulator::default();
    let lines = concat!(
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"type\":\"function\",\"function\":{\"name\":\"file_read\",\"arguments\":\"{\\\"path\\\":\"}}]}}]}\n",
        // Full-prefix resend (some upstream providers resend the full prefix instead of delta)
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"{\\\"path\\\":\\\"a.md\\\"\"}}]}}]}\n",
        // Normal incremental tail
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"}\"}}]}}]}\n",
        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n",
        "data: [DONE]\n"
    );
    acc.push_bytes(lines.as_bytes(), |_| {}).unwrap();
    let resp = acc.finish(|_| {}).unwrap();
    assert_eq!(resp.tool_calls.len(), 1);
    assert_eq!(resp.tool_calls[0].id, "call_1");
    assert_eq!(resp.tool_calls[0].function.name, "file_read");
    assert_eq!(resp.tool_calls[0].function.arguments, "{\"path\":\"a.md\"}");
}

/// Positive + Negative: orphan tool_calls are repaired before dispatch, and historical
/// `reasoning_content` is stripped from assembled LLM messages.
#[test]
fn session_repairs_orphan_tool_calls_and_strips_old_reasoning() {
    let tmp = TempDir::new().unwrap();
    let mut store = SessionStore::open(tmp.path(), "system", "c1").unwrap();

    store
        .append(SessionEntry {
            seq: 0,
            ts: String::new(),
            role: "user".into(),
            content: Some("查一下状态".into()),
            reasoning_content: None,
            tool_calls: None,
            tool_call_id: None,
            name: None,
            usage: None,
        })
        .unwrap();

    // Simulate a crash right after assistant emitted a tool_call (no role:tool reply logged).
    store
        .append(SessionEntry {
            seq: 0,
            ts: String::new(),
            role: "assistant".into(),
            content: None,
            reasoning_content: Some("秘密内部思考链".into()),
            tool_calls: Some(vec![ToolCall {
                id: "call_orphan".into(),
                kind: "function".into(),
                function: ToolCallFunction {
                    name: "file_list".into(),
                    arguments: "{}".into(),
                },
            }]),
            tool_call_id: None,
            name: None,
            usage: None,
        })
        .unwrap();

    let repaired = store.repair_orphans().unwrap();
    assert_eq!(repaired, 1);

    let msgs = store.assemble_messages("SYS").unwrap();
    // system + user + assistant + synthetic tool reply
    assert_eq!(msgs.len(), 4);
    assert_eq!(msgs[2]["role"], "assistant");
    // Invariant 2: historical reasoning_content must NOT be sent back to LLM.
    assert!(msgs[2].get("reasoning_content").is_none());
    assert_eq!(msgs[3]["role"], "tool");
    assert_eq!(msgs[3]["tool_call_id"], "call_orphan");
    assert!(msgs[3]["content"]
        .as_str()
        .unwrap()
        .contains("interrupted"));
}

/// Regression test (phone 2026-12-26 receipt): consecutive user entries left by interrupted
/// turns must coalesce so upstream never sees illegal `user -> user` sequences.
#[test]
fn session_coalesces_consecutive_user_messages() {
    let tmp = TempDir::new().unwrap();
    let mut store = SessionStore::open(tmp.path(), "system", "c2").unwrap();
    for msg in ["给我一份极简晨报摘要", "给我一份极简晨报摘要", "再加一条"] {
        store
            .append(SessionEntry {
                seq: 0,
                ts: String::new(),
                role: "user".into(),
                content: Some(msg.into()),
                reasoning_content: None,
                tool_calls: None,
                tool_call_id: None,
                name: None,
                usage: None,
            })
            .unwrap();
    }
    let msgs = store.assemble_messages("SYS").unwrap();
    assert_eq!(msgs.len(), 2); // system + single coalesced user message
    assert_eq!(msgs[1]["content"], "给我一份极简晨报摘要\n再加一条");
}

/// Negative: sandbox blocks `/etc/aginx`, `/var/lib/aginx/secret`, and escaping `/home`.
#[test]
fn sandbox_denies_platform_root_secrets_and_escape() {
    let tmp = TempDir::new().unwrap();
    let ws = Workspace::load(tmp.path(), "system");

    for bad in [
        "/etc/aginx/device.toml",
        "/var/lib/aginx/secret/key",
        "../../etc/passwd",
    ] {
        let err = resolve_sandboxed_path(&ws, bad).expect_err("must be denied");
        assert!(
            err.to_string().contains("PermissionDenied"),
            "expected PermissionDenied for {bad}, got: {err}"
        );
    }

    // Positive control: path inside workspace succeeds.
    let ok = resolve_sandboxed_path(&ws, "notes/today.md").unwrap();
    assert!(ok.ends_with("notes/today.md"));
}

/// Negative: `ui_write` rejects malformed TOML before touching disk (never bricks UI).
#[tokio::test]
async fn ui_write_rejects_invalid_toml_and_accepts_valid_toml() {
    let tmp = TempDir::new().unwrap();
    let ws = Workspace::load(tmp.path(), "system");

    // Negative: broken TOML
    let err = execute_tool(
        &ws,
        "ui_write",
        &json!({ "rel_path": "theme.toml", "content": "[theme\nbroken = " }),
    )
    .await
    .expect_err("invalid TOML must be rejected");
    assert!(err.to_string().contains("invalid TOML"));
    assert!(!tmp.path().join("ui/theme.toml").exists());

    // Negative: path traversal
    let err = execute_tool(
        &ws,
        "ui_write",
        &json!({ "rel_path": "../escape.toml", "content": "a = 1\n" }),
    )
    .await
    .expect_err("traversal must be rejected");
    assert!(err.to_string().contains("PermissionDenied"));

    // Positive: valid TOML writes file and signals ui_reload
    let out = execute_tool(
        &ws,
        "ui_write",
        &json!({ "rel_path": "theme.toml", "content": "mode = \"dark\"\naccent = \"#22c55e\"\n" }),
    )
    .await
    .unwrap();
    assert!(out.ui_reload);
    assert!(tmp.path().join("ui/theme.toml").exists());

    // Negative: layout.toml with unknown block type must be rejected before disk write
    let err = execute_tool(
        &ws,
        "ui_write",
        &json!({ "rel_path": "layout.toml", "content": "[[block]]\ntype = \"hallucinated\"\n" }),
    )
    .await
    .expect_err("unknown layout block must be rejected");
    assert!(err.to_string().contains("unknown type"));
    assert!(!tmp.path().join("ui/layout.toml").exists());

    // Positive: valid layout.toml and diting mini-app HTML both accepted
    let out_l = execute_tool(
        &ws,
        "ui_write",
        &json!({
            "rel_path": "layout.toml",
            "content": "style = \"zen\"\n[[block]]\ntype = \"clock_hero\"\n[[block]]\ntype = \"voice_bar\"\n"
        }),
    )
    .await
    .unwrap();
    assert!(out_l.ui_reload);
    assert!(tmp.path().join("ui/layout.toml").exists());

    let err_html = execute_tool(
        &ws,
        "ui_write",
        &json!({ "rel_path": "apps/sudoku/index.html", "content": "   " }),
    )
    .await
    .expect_err("empty HTML must be rejected");
    assert!(err_html.to_string().contains("invalid HTML"));

    let out_h = execute_tool(
        &ws,
        "ui_write",
        &json!({ "rel_path": "apps/sudoku/index.html", "content": "<html><body>sudoku</body></html>" }),
    )
    .await
    .unwrap();
    assert!(out_h.ui_reload);
    assert!(tmp.path().join("ui/apps/sudoku/index.html").exists());
}

/// Negative: `bash` strips sensitive API keys from child environment.
#[tokio::test]
async fn bash_strips_sensitive_env_vars() {
    let tmp = TempDir::new().unwrap();
    let ws = Workspace::load(tmp.path(), "system");

    unsafe { std::env::set_var("AGINXBRAIN_API_KEY", "sk-super-secret-unit-test") };
    let out = execute_tool(&ws, "bash", &json!({ "command": "env" }))
        .await
        .unwrap();
    assert!(
        !out.content.contains("sk-super-secret-unit-test"),
        "AGINXBRAIN_API_KEY leaked into bash output!"
    );
}

/// Negative: trace redactor replaces secrets with `«REDACTED»`.
#[test]
fn trace_redacts_secret_patterns() {
    let s = redact_secrets("please use api_key=sk-abc123 and token: Bearer xyz999");
    assert!(!s.contains("sk-abc123"));
    assert!(!s.contains("xyz999"));
    assert!(s.contains("«REDACTED»"));
}

/// End-to-end positive test: mock SSE server drives a 2-step ReAct turn (ui_write + final reply).
#[tokio::test]
async fn mock_sse_end_to_end_tool_loop_and_ui_reload() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    // Mock aginxbrain server: turn 1 returns a ui_write tool call, turn 2 returns final text.
    let server = tokio::spawn(async move {
        for turn in 0..2 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 16 * 1024];
            let _ = sock.read(&mut buf).await.unwrap();

            let body = if turn == 0 {
                concat!(
                    "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_ui\",\"type\":\"function\",\"function\":{\"name\":\"ui_write\",\"arguments\":\"{\\\"rel_path\\\":\\\"theme.toml\\\",\\\"content\\\":\\\"mode = 'dark'\\\\n\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
                    "data: [DONE]\n\n"
                )
            } else {
                concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"已切换暗色主题。\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":6,\"total_tokens\":16}}\n\n",
                    "data: [DONE]\n\n"
                )
            };

            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            sock.shutdown().await.unwrap();
        }
    });

    let tmp = TempDir::new().unwrap();
    let ws = Workspace::load(tmp.path(), "system");
    let mut session = SessionStore::open(tmp.path(), "system", "phone-1").unwrap();
    let brain = BrainClient::new(BrainConfig {
        base_url: format!("http://{addr}"),
        api_key: "test-key".into(),
        model: "auto".into(),
        connect_timeout: Duration::from_secs(5),
        first_token_timeout: Duration::from_secs(5),
        frame_timeout: Duration::from_secs(5),
    })
    .unwrap();

    let mut saw_ui_reload = false;
    let res = run_turn(&brain, &ws, &mut session, "换成暗色主题", |ev| {
        if matches!(ev, AgentEvent::UiReload) {
            saw_ui_reload = true;
        }
    })
    .await
    .unwrap();

    server.await.unwrap();

    assert_eq!(res.reply, "已切换暗色主题。");
    assert_eq!(res.steps, 2);
    assert!(res.ui_reloaded);
    assert!(saw_ui_reload);
    assert!(tmp.path().join("ui/theme.toml").exists());
    assert!(session.log_path().exists());
}

/// Positive + Negative: BrainClient refreshes HTTP client and recovers from a dropped TCP
/// socket on retry, while failing fast (1 attempt) on non-retryable HTTP 400.
#[tokio::test]
async fn brain_refreshes_http_on_transport_drop_and_fails_fast_on_400() {
    // 1. Positive: drop connection on attempt 1, succeed on attempt 2.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let hits_srv = hits.clone();
    let srv = tokio::spawn(async move {
        for i in 0..2 {
            let (mut sock, _) = listener.accept().await.unwrap();
            hits_srv.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut buf = vec![0u8; 4096];
            let _ = sock.read(&mut buf).await;
            if i == 0 {
                // Immediately drop TCP socket (simulates half-open / AP blip).
                drop(sock);
                continue;
            }
            let body = "data: {\"choices\":[{\"delta\":{\"content\":\"恢复正常\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            sock.shutdown().await.unwrap();
        }
    });

    let brain = BrainClient::new(BrainConfig {
        base_url: format!("http://{addr}"),
        api_key: "test-key".into(),
        model: "opus".into(),
        connect_timeout: Duration::from_secs(5),
        first_token_timeout: Duration::from_secs(5),
        frame_timeout: Duration::from_secs(5),
    })
    .unwrap();
    let msgs = vec![json!({"role": "user", "content": "hi"})];
    let resp = brain.stream_chat(&msgs, &[], None, |_| {}).await.unwrap();
    srv.await.unwrap();
    assert_eq!(resp.content, "恢复正常");
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 2);

    // 2. Negative: HTTP 400 fails immediately without retrying.
    let l2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr2 = l2.local_addr().unwrap();
    let hits2 = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let hits2_srv = hits2.clone();
    let srv2 = tokio::spawn(async move {
        let (mut sock, _) = l2.accept().await.unwrap();
        hits2_srv.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mut buf = vec![0u8; 4096];
        let _ = sock.read(&mut buf).await;
        let resp = "HTTP/1.1 400 Bad Request\r\nContent-Length: 9\r\nConnection: close\r\n\r\nbad-input";
        sock.write_all(resp.as_bytes()).await.unwrap();
        sock.shutdown().await.unwrap();
    });
    let brain2 = BrainClient::new(BrainConfig {
        base_url: format!("http://{addr2}"),
        api_key: "test-key".into(),
        model: "opus".into(),
        connect_timeout: Duration::from_secs(5),
        first_token_timeout: Duration::from_secs(5),
        frame_timeout: Duration::from_secs(5),
    })
    .unwrap();
    let err = brain2.stream_chat(&msgs, &[], None, |_| {}).await.unwrap_err();
    srv2.await.unwrap();
    assert!(err.to_string().contains("HTTP 400"));
    assert_eq!(hits2.load(std::sync::atomic::Ordering::SeqCst), 1);
}
