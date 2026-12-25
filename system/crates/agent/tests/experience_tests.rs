use std::fs;
use std::time::Duration;

use aginx_agent::brain::{BrainClient, BrainConfig};
use aginx_agent::experience::{ExperienceOutcome, ExperienceStore};
use aginx_agent::loop_runner::run_turn;
use aginx_agent::session::SessionStore;
use aginx_agent::tools::execute_tool;
use aginx_agent::workspace::Workspace;
use serde_json::json;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Positive: recording positive/negative experiences generates `EXPERIENCE.md`,
/// supports search, and injects only domain-relevant lessons into Workspace prompt.
#[test]
fn experience_store_records_rebuilds_md_and_injects_by_domain() {
    let tmp = TempDir::new().unwrap();

    ExperienceStore::record(
        tmp.path(),
        "system",
        ExperienceOutcome::Positive,
        "修改手机主题",
        "使用 ui_write 先验证 TOML 再落盘一次成功",
        "改界面优先调用 ui_write",
        "agent",
    )
    .unwrap();
    ExperienceStore::record(
        tmp.path(),
        "global",
        ExperienceOutcome::Negative,
        "长网页抓取",
        "直接抓取无分页大页面容易超时",
        "先查摘要再定向抓正文",
        "agent",
    )
    .unwrap();
    ExperienceStore::record(
        tmp.path(),
        "unrelated-domain",
        ExperienceOutcome::Positive,
        "他域任务",
        "不应注入到 system 提示词",
        "",
        "agent",
    )
    .unwrap();

    // Derived EXPERIENCE.md exists and contains both ✓ and ✗ markers
    let md = fs::read_to_string(ExperienceStore::markdown_path(tmp.path())).unwrap();
    assert!(md.contains("✓"));
    assert!(md.contains("✗"));
    assert!(md.contains("修改手机主题"));

    // Prompt injection filters strictly to agent_id + global
    let ws = Workspace::load(tmp.path(), "system");
    assert!(ws.system_prompt.contains("## EXPERIENCE LESSONS"));
    assert!(ws.system_prompt.contains("修改手机主题"));
    assert!(ws.system_prompt.contains("长网页抓取"));
    assert!(!ws.system_prompt.contains("不应注入到 system 提示词"));

    // Keyword search finds specific lessons
    let hits = ExperienceStore::search(tmp.path(), "TOML ui_write", Some("system"), 5);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].outcome, ExperienceOutcome::Positive);
}

/// Negative: secret values in experience entries are scrubbed in BOTH `log.jsonl` and `EXPERIENCE.md`,
/// and invalid outcomes are rejected.
#[tokio::test]
async fn experience_redacts_secrets_and_rejects_invalid_outcome() {
    let tmp = TempDir::new().unwrap();
    let ws = Workspace::load(tmp.path(), "system");

    // Negative: invalid outcome rejected
    let err = execute_tool(
        &ws,
        "experience_record",
        &json!({
            "domain": "system",
            "outcome": "maybe",
            "task": "t",
            "lesson": "l"
        }),
    )
    .await
    .expect_err("invalid outcome must fail");
    assert!(err.to_string().contains("invalid experience outcome"));

    // Positive + Negative secret redaction
    execute_tool(
        &ws,
        "experience_record",
        &json!({
            "domain": "system",
            "outcome": "negative",
            "task": "测试 token: Bearer sk-very-secret-42",
            "lesson": "不要把 api_key=sk-leak-999 写进日志",
            "action": "走 secretd"
        }),
    )
    .await
    .unwrap();

    let log_raw = fs::read_to_string(ExperienceStore::log_path(tmp.path())).unwrap();
    let md_raw = fs::read_to_string(ExperienceStore::markdown_path(tmp.path())).unwrap();
    for text in [&log_raw, &md_raw] {
        assert!(!text.contains("sk-very-secret-42"));
        assert!(!text.contains("sk-leak-999"));
        assert!(text.contains("«REDACTED»"));
    }
}

/// End-to-end positive test: when a model repeats the exact same broken tool call 3 times,
/// the Ping-Pong circuit breaker trips AND automatically records a Negative lesson into
/// `/home/experience/` that is immediately injected into the next turn's prompt.
#[tokio::test]
async fn circuit_breaker_auto_records_negative_experience_for_next_turn() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    // Mock server always requests the exact same forbidden path read -> trips circuit breaker on step 3
    let server = tokio::spawn(async move {
        for _ in 0..3 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 16 * 1024];
            let _ = sock.read(&mut buf).await.unwrap();
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_loop\",\"type\":\"function\",\"function\":{\"name\":\"file_read\",\"arguments\":\"{\\\"path\\\":\\\"/etc/aginx/device.toml\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
                "data: [DONE]\n\n"
            );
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
    let mut session = SessionStore::open(tmp.path(), "system", "loop-test").unwrap();
    let brain = BrainClient::new(BrainConfig {
        base_url: format!("http://{addr}"),
        api_key: "test".into(),
        model: "auto".into(),
        connect_timeout: Duration::from_secs(5),
        first_token_timeout: Duration::from_secs(5),
        frame_timeout: Duration::from_secs(5),
    })
    .unwrap();

    let res = run_turn(&brain, &ws, &mut session, "强行读受保护配置", |_| {})
        .await
        .unwrap();
    server.await.unwrap();

    assert_eq!(res.stop_reason, "circuit_breaker");

    // Verify negative experience was automatically recorded
    let exps = ExperienceStore::load_all(tmp.path());
    assert_eq!(exps.len(), 1);
    assert_eq!(exps[0].outcome, ExperienceOutcome::Negative);
    assert_eq!(exps[0].source, "auto_failure");
    assert!(exps[0].lesson.contains("circuit_breaker"));

    // Next workspace load immediately sees the recorded negative pitfall in its system prompt
    let next_ws = Workspace::load(tmp.path(), "system");
    assert!(next_ws.system_prompt.contains("## EXPERIENCE LESSONS"));
    assert!(next_ws.system_prompt.contains("circuit_breaker"));
}
