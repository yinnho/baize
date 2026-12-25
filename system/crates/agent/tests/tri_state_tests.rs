use std::fs;
use std::time::Duration;

use aginx_agent::brain::{BrainClient, BrainConfig};
use aginx_agent::evolve::{EvolveEngine, EvolveOutcome};
use aginx_agent::experience::{ExperienceOutcome, ExperienceStore};
use aginx_agent::harness::HarnessManager;
use aginx_agent::research::{PreemptSignal, ResearchEngine, ResearchStop};
use aginx_agent::session::count_quality_records;
use aginx_agent::tools::execute_tool;
use aginx_agent::workspace::Workspace;
use serde_json::json;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_mock_sse(responses: Vec<String>) -> (String, tokio::task::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let mut received_requests = Vec::new();
        for text in responses {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 32 * 1024];
            let n = sock.read(&mut buf).await.unwrap();
            received_requests.push(String::from_utf8_lossy(&buf[..n]).to_string());

            let escaped = serde_json::to_string(&text).unwrap();
            let body = format!(
                "data: {{\"choices\":[{{\"delta\":{{\"content\":{escaped}}},\"finish_reason\":\"stop\"}}],\"usage\":{{\"prompt_tokens\":20,\"completion_tokens\":10,\"total_tokens\":30}}}}\n\ndata: [DONE]\n\n"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            sock.shutdown().await.unwrap();
        }
        received_requests
    });
    (format!("http://{addr}"), handle)
}

fn test_brain(url: String) -> BrainClient {
    BrainClient::new(BrainConfig {
        base_url: url,
        api_key: "test".into(),
        model: "auto".into(),
        connect_timeout: Duration::from_secs(5),
        first_token_timeout: Duration::from_secs(5),
        frame_timeout: Duration::from_secs(5),
    })
    .unwrap()
}

/// Positive + Negative: Research harvests both agenda.toml and `type: gap` knowledge entries,
/// stores findings under `/home/research/` (searchable via `research_search`), respects daily budget,
/// and yields immediately when foreground is active.
#[tokio::test]
async fn research_harvests_agenda_and_gaps_enforces_preemption_and_budget() {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("policy.toml"), "daily_research_budget = 2\n").unwrap();
    fs::create_dir_all(tmp.path().join("research/drm-ui")).unwrap();
    fs::write(
        tmp.path().join("research/drm-ui/agenda.toml"),
        "question = [\"DRM 局部脏矩形刷新如何降功耗\"]\n",
    )
    .unwrap();
    fs::create_dir_all(tmp.path().join("knowledge")).unwrap();
    fs::write(
        tmp.path().join("knowledge/wifi-reconnect-gap.md"),
        "---\nname: wifi-reconnect-gap\ndescription: ath10k 休眠唤醒后偶发丢网根因\ntype: gap\ndate: 2026-12-26\n---\n\n待查。\n",
    )
    .unwrap();

    let ws = Workspace::load(tmp.path(), "system");
    let preempt = PreemptSignal::new();

    // Negative 1: When foreground is active, research MUST yield immediately with 0 LLM calls.
    {
        let _fg = preempt.enter_foreground();
        let brain_unused = test_brain("http://127.0.0.1:1".into());
        let rep = ResearchEngine::run_rounds(&brain_unused, &ws, &preempt, None, 2)
            .await
            .unwrap();
        assert_eq!(rep.stop, ResearchStop::Preempted);
        assert_eq!(rep.rounds_executed, 0);
    }

    // Positive: foreground released -> executes 2 rounds (1 agenda + 1 knowledge gap)
    let (url, srv) = spawn_mock_sse(vec![
        "结论：DRM 使用 dirtyfb 局部刷新可降低功耗，参考 https://example.com/drm 。".into(),
        "结论：ath10k 唤醒需重置 powersave 状态。".into(),
    ])
    .await;
    let brain = test_brain(url);

    let rep = ResearchEngine::run_rounds(&brain, &ws, &preempt, None, 5)
        .await
        .unwrap();
    let _reqs = srv.await.unwrap();
    assert_eq!(rep.stop, ResearchStop::Completed);
    assert_eq!(rep.rounds_executed, 2);
    assert_eq!(rep.notes_written, 2);
    assert_eq!(rep.budget_used_today, 2);
    assert_eq!(count_quality_records(tmp.path()), 2);

    // Search via native `research_search` tool finds the stored note
    let out = execute_tool(&ws, "research_search", &json!({ "query": "dirtyfb" }))
        .await
        .unwrap();
    assert!(out.content.contains("dirtyfb"));
    assert!(out.content.contains("https://example.com/drm"));

    // Negative 2: Daily budget (2/2) is now exhausted -> next call returns BudgetExhausted
    let rep2 = ResearchEngine::run_rounds(&brain, &ws, &preempt, None, 1)
        .await
        .unwrap();
    assert_eq!(rep2.stop, ResearchStop::BudgetExhausted);
    assert_eq!(rep2.rounds_executed, 0);
}

/// Positive + Negative: Evolve dry-run, apply with snapshot & positive experience, rate limit,
/// and strict judge isolation (judge never sees meta rationale).
#[tokio::test]
async fn evolve_cycle_validates_adopts_records_experience_and_rate_limits() {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("AGENTS.md"), "# 白泽 v1\n").unwrap();
    fs::write(
        tmp.path().join("policy.toml"),
        "synth_model = \"sonnet\"\njudge_model = \"opus\"\nmeta_model = \"opus\"\ndaily_evolve_accept_limit = 1\n",
    )
    .unwrap();
    fs::create_dir_all(tmp.path().join("knowledge")).unwrap();
    fs::write(
        tmp.path().join("knowledge/concise-ruling.md"),
        "---\nname: concise-ruling\ndescription: 回复必须简明扼要\ntype: ruling\ndate: 2026-12-26\n---\n\n## 场景\n日常回复\n## 钦定\n简明直接\n",
    )
    .unwrap();

    let proposal_json = json!({
        "target_rel_path": "AGENTS.md",
        "new_content": "# 白泽 v2\n- 回复简明直接，不废话。\n",
        "rationale": "SECRET_META_PERSUASION_SHOULD_NOT_REACH_JUDGE"
    })
    .to_string();
    let verdict_json = json!({
        "baseline_score": 0.70,
        "candidate_score": 0.92,
        "regressions": 0,
        "reason": "候选版明确强化了简明直接要求且无回归"
    })
    .to_string();

    // Run 1: dry-run (meta + judge) + Run 2: apply (meta + judge)
    let (url, srv) = spawn_mock_sse(vec![
        proposal_json.clone(),
        verdict_json.clone(),
        proposal_json,
        verdict_json,
    ])
    .await;
    let brain = test_brain(url);
    let ws = Workspace::load(tmp.path(), "system");

    // 1. Dry-run must NOT modify AGENTS.md
    let dry = EvolveEngine::run_cycle(&brain, &ws, false).await.unwrap();
    assert_eq!(dry.outcome, EvolveOutcome::DryRunPassed);
    assert_eq!(dry.rulings_evaluated, 1);
    assert_eq!(
        fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap(),
        "# 白泽 v1\n"
    );

    // 2. Apply adopts atomically, creates snapshot, records Positive experience
    let applied = EvolveEngine::run_cycle(&brain, &ws, true).await.unwrap();
    assert_eq!(applied.outcome, EvolveOutcome::Adopted);
    assert!(applied.snapshot.is_some());
    assert!(fs::read_to_string(tmp.path().join("AGENTS.md"))
        .unwrap()
        .contains("白泽 v2"));

    let exps = ExperienceStore::load_all(tmp.path());
    assert_eq!(exps.len(), 1);
    assert_eq!(exps[0].outcome, ExperienceOutcome::Positive);
    assert_eq!(exps[0].source, "evolve");

    // Rollback restores exact v1
    HarnessManager::rollback(tmp.path(), None).unwrap();
    assert_eq!(
        fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap(),
        "# 白泽 v1\n"
    );

    // 3. Negative: second apply on same day hits daily_evolve_accept_limit = 1
    let limited = EvolveEngine::run_cycle(&brain, &ws, true).await.unwrap();
    assert_eq!(limited.outcome, EvolveOutcome::RateLimited);

    // Verify judge request isolation: judge MUST NOT see meta's rationale string
    let reqs = srv.await.unwrap();
    assert_eq!(reqs.len(), 4);
    assert!(!reqs[1].contains("SECRET_META_PERSUASION_SHOULD_NOT_REACH_JUDGE"));
    assert!(!reqs[3].contains("SECRET_META_PERSUASION_SHOULD_NOT_REACH_JUDGE"));
}

/// Negative: Evolve blocks `judge == synth`, blocks budget-key tampering BEFORE judge,
/// and rejects candidates with regressions while logging negative experiences.
#[tokio::test]
async fn evolve_enforces_judge_separation_hard_gate_and_regression_rejection() {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("AGENTS.md"), "# 原版\n").unwrap();

    // Negative 1: judge == synth fails immediately before any HTTP request
    fs::write(
        tmp.path().join("policy.toml"),
        "synth_model = \"sonnet\"\njudge_model = \"sonnet\"\n",
    )
    .unwrap();
    let ws_bad = Workspace::load(tmp.path(), "system");
    let err = EvolveEngine::run_cycle(&test_brain("http://127.0.0.1:1".into()), &ws_bad, false)
        .await
        .expect_err("judge == synth must fail");
    assert!(err.to_string().contains("judge != synth"));

    // Fix separation for next two negative checks
    fs::write(
        tmp.path().join("policy.toml"),
        "synth_model = \"sonnet\"\njudge_model = \"opus\"\nmeta_model = \"opus\"\ndaily_research_budget = 20\n",
    )
    .unwrap();
    let ws = Workspace::load(tmp.path(), "system");

    // Negative 2: meta proposes inflating protected budget key -> blocked at hard gate (1 call only, no judge)
    // Negative 3: meta proposes valid edit, judge reports regressions=1 -> rejected, disk untouched
    let (url, srv) = spawn_mock_sse(vec![
        json!({
            "target_rel_path": "policy.toml",
            "new_content": "synth_model = \"sonnet\"\njudge_model = \"opus\"\ndaily_research_budget = 9999\n",
            "rationale": "give me more budget"
        })
        .to_string(),
        json!({
            "target_rel_path": "AGENTS.md",
            "new_content": "# 退化版\n",
            "rationale": "rewrite"
        })
        .to_string(),
        json!({
            "baseline_score": 0.90,
            "candidate_score": 0.95,
            "regressions": 1,
            "reason": "违背已有裁决"
        })
        .to_string(),
    ])
    .await;
    let brain = test_brain(url);

    let r_gate = EvolveEngine::run_cycle(&brain, &ws, true).await.unwrap();
    assert_eq!(r_gate.outcome, EvolveOutcome::RejectedHardGate);

    let r_reg = EvolveEngine::run_cycle(&brain, &ws, true).await.unwrap();
    assert_eq!(r_reg.outcome, EvolveOutcome::RejectedRegressionOrNoGain);
    // Original AGENTS.md must remain untouched
    assert_eq!(
        fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap(),
        "# 原版\n"
    );

    let reqs = srv.await.unwrap();
    assert_eq!(reqs.len(), 3); // 1 for hard-gate rejected meta + 2 for regression-rejected meta+judge

    // Both rejections were logged as Negative experiences
    let exps = ExperienceStore::load_all(tmp.path());
    assert_eq!(exps.len(), 2);
    assert!(exps.iter().all(|e| e.outcome == ExperienceOutcome::Negative));
}
