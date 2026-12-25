use std::fs;
use std::time::Duration;

use aginx_agent::brain::{BrainClient, BrainConfig};
use aginx_agent::harness::HarnessManager;
use aginx_agent::loop_runner::run_turn;
use aginx_agent::session::{count_quality_records, quality_log_path, QualityRecord, SessionStore};
use aginx_agent::workspace::Workspace;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Positive + Negative: `omitted-is-inherited` policy layering, budget clamping, and `judge != synth`.
#[test]
fn policy_inheritance_clamps_child_budgets_and_enforces_judge_separation() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("policy.toml"),
        r#"
model = "sonnet"
synth_model = "sonnet"
judge_model = "opus"
max_steps = 12
retain_turns = 8
allow_bash = true
daily_research_budget = 10
daily_evolve_accept_limit = 2
"#,
    )
    .unwrap();

    let wf_dir = tmp.path().join("workflows/writer");
    fs::create_dir_all(&wf_dir).unwrap();
    // Child omits model/max_steps/retain_turns (should inherit!) and attempts to enlarge budgets (must clamp!)
    fs::write(
        wf_dir.join("policy.toml"),
        r#"
api_legs = ["weixin-oa"]
daily_research_budget = 999
daily_evolve_accept_limit = 50
"#,
    )
    .unwrap();

    let sys = Workspace::load(tmp.path(), "system");
    assert_eq!(sys.policy.model.as_deref(), Some("sonnet"));
    assert_eq!(sys.policy.max_steps, 12);
    assert!(sys.allow_bash());
    sys.policy.validate_judge_separation().unwrap();

    let child = Workspace::load(tmp.path(), "writer");
    // Omitted fields inherited from root
    assert_eq!(child.policy.model.as_deref(), Some("sonnet"));
    assert_eq!(child.policy.max_steps, 12);
    assert_eq!(child.policy.retain_turns, 8);
    assert_eq!(child.policy.api_legs, vec!["weixin-oa"]);
    // Child does NOT inherit allow_bash=true unless explicitly set
    assert!(!child.allow_bash());
    // Negative: enlarged child budgets are strictly clamped to root ceiling
    assert_eq!(child.policy.daily_research_budget, 10);
    assert_eq!(child.policy.daily_evolve_accept_limit, 2);

    // Negative: setting judge_model == synth_model MUST fail validation
    let mut bad = child.policy.clone();
    bad.judge_model = bad.synth_model.clone();
    let err = bad
        .validate_judge_separation()
        .expect_err("judge == synth must fail");
    assert!(err.to_string().contains("judge != synth"));
}

/// Positive: Harness whitelist apply_change + parent-chain rollback restores exact prior tree
/// and removes newly added whitelisted files.
#[test]
fn harness_apply_change_and_rollback_restores_exact_state() {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("AGENTS.md"), "# Original Persona\n").unwrap();
    fs::write(
        tmp.path().join("policy.toml"),
        "max_steps = 16\ndaily_research_budget = 20\n",
    )
    .unwrap();

    // Mutate AGENTS.md via HarnessManager (auto-captures pre-change baseline + post-change snapshot)
    let snap1 = HarnessManager::apply_change(
        tmp.path(),
        "AGENTS.md",
        "# Evolved Persona v2\n",
        "evolve persona",
    )
    .unwrap();
    assert!(snap1.parent_id.is_some());
    assert_eq!(
        fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap(),
        "# Evolved Persona v2\n"
    );

    // Add a new file inside ui/ whitelist
    let snap2 = HarnessManager::apply_change(
        tmp.path(),
        "ui/theme.toml",
        "mode = \"dark\"\naccent = \"#22c55e\"\n",
        "customize theme",
    )
    .unwrap();
    assert_eq!(snap2.parent_id.as_deref(), Some(snap1.id.as_str()));
    assert!(tmp.path().join("ui/theme.toml").exists());

    // Roll back one step -> ui/theme.toml removed, AGENTS.md stays v2
    let rb1 = HarnessManager::rollback(tmp.path(), None).unwrap();
    assert_eq!(rb1.id, snap1.id);
    assert!(!tmp.path().join("ui/theme.toml").exists());
    assert_eq!(
        fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap(),
        "# Evolved Persona v2\n"
    );

    // Roll back to initial baseline -> AGENTS.md restored to original
    let _rb0 = HarnessManager::rollback(tmp.path(), None).unwrap();
    assert_eq!(
        fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap(),
        "# Original Persona\n"
    );
}

/// Negative: HarnessManager rejects non-whitelisted paths, traversal, broken TOML,
/// and attempts to modify protected budget keys in `policy.toml`.
#[test]
fn harness_rejects_outside_whitelist_bad_toml_and_budget_mutation() {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("policy.toml"),
        "max_steps = 16\ndaily_research_budget = 20\ndaily_evolve_accept_limit = 2\n",
    )
    .unwrap();

    // Outside whitelist / traversal
    for forbidden in [
        "sessions/system/log.jsonl",
        "traces/2026-12-26.md",
        "harnesses/current",
        "../etc/aginx/device.toml",
        "/etc/aginx/device.toml",
        "secret/keys.json",
    ] {
        let err = HarnessManager::apply_change(tmp.path(), forbidden, "bad", "attack")
            .expect_err("forbidden path must fail");
        assert!(
            err.to_string().contains("PermissionDenied"),
            "expected PermissionDenied for {forbidden}, got: {err}"
        );
    }

    // Broken TOML rejected before touching disk
    let err = HarnessManager::apply_change(tmp.path(), "ui/theme.toml", "mode = [bad", "bad toml")
        .expect_err("broken TOML must fail");
    assert!(err.to_string().contains("invalid TOML"));
    assert!(!tmp.path().join("ui/theme.toml").exists());

    // Protected budget key mutation rejected
    let err = HarnessManager::apply_change(
        tmp.path(),
        "policy.toml",
        "max_steps = 12\ndaily_research_budget = 9999\ndaily_evolve_accept_limit = 2\n",
        "inflate budget",
    )
    .expect_err("budget key mutation must fail");
    assert!(err.to_string().contains("protected budget key"));

    // Positive control: modifying non-budget key (max_steps) while preserving budget keys succeeds
    HarnessManager::apply_change(
        tmp.path(),
        "policy.toml",
        "max_steps = 12\ndaily_research_budget = 20\ndaily_evolve_accept_limit = 2\n",
        "tune max_steps",
    )
    .unwrap();
}

/// Positive: `run_turn` automatically records structured telemetry in `/home/sessions/quality.jsonl`.
#[tokio::test]
async fn run_turn_appends_quality_ledger_entry() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = vec![0u8; 8192];
        let _ = sock.read(&mut buf).await.unwrap();
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"收到。\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":42,\"completion_tokens\":7,\"total_tokens\":49}}\n\n",
            "data: [DONE]\n\n"
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        sock.write_all(resp.as_bytes()).await.unwrap();
        sock.shutdown().await.unwrap();
    });

    let tmp = TempDir::new().unwrap();
    let ws = Workspace::load(tmp.path(), "system");
    let mut session = SessionStore::open(tmp.path(), "system", "q1").unwrap();
    let brain = BrainClient::new(BrainConfig {
        base_url: format!("http://{addr}"),
        api_key: "test".into(),
        model: "auto".into(),
        connect_timeout: Duration::from_secs(5),
        first_token_timeout: Duration::from_secs(5),
        frame_timeout: Duration::from_secs(5),
    })
    .unwrap();

    let _ = run_turn(&brain, &ws, &mut session, "测试记账", |_| {})
        .await
        .unwrap();
    server.await.unwrap();

    assert_eq!(count_quality_records(tmp.path()), 1);
    let line = fs::read_to_string(quality_log_path(tmp.path())).unwrap();
    let rec: QualityRecord = serde_json::from_str(line.trim()).unwrap();
    assert_eq!(rec.agent_id, "system");
    assert_eq!(rec.conv_key, "q1");
    assert_eq!(rec.mode, "react");
    assert!(rec.ok);
    assert_eq!(rec.steps, 1);
    assert_eq!(rec.tool_errors, 0);
    assert_eq!(rec.prompt_tokens, 42);
    assert_eq!(rec.completion_tokens, 7);
}
