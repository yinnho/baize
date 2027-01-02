//! ReAct agent loop with Ping-Pong circuit breaker and shell event streaming.

use std::collections::HashMap;
use std::time::Instant;

use anyhow::Result;
use chrono::Utc;
use serde::Serialize;
use serde_json::Value;

use crate::brain::{BrainClient, Usage};
use crate::experience::{ExperienceOutcome, ExperienceStore};
use crate::session::{append_quality, append_trace, QualityRecord, SessionEntry, SessionStore};
use crate::tools::{execute_tool, tool_definitions};
use crate::workspace::Workspace;

const PING_PONG_LIMIT: usize = 3;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum AgentEvent {
    Chunk { text: String },
    ToolStatus { name: String, status: String },
    UiReload,
    Done { stop_reason: String, steps: usize },
}

#[derive(Debug, Clone)]
pub struct TurnResult {
    pub reply: String,
    pub stop_reason: String,
    pub steps: usize,
    pub ui_reloaded: bool,
    pub usage: Option<Usage>,
}

pub async fn run_turn<F>(
    brain: &BrainClient,
    ws: &Workspace,
    session: &mut SessionStore,
    user_message: &str,
    mut on_event: F,
) -> Result<TurnResult>
where
    F: FnMut(AgentEvent),
{
    // Invariant 3: always repair orphan tool calls before dispatching.
    let _ = session.repair_orphans()?;
    // Keep active conversation window bounded so multi-turn chats never snowball.
    let _ = session.trim_window_to_user_boundary(ws.policy.retain_turns);

    session.append(SessionEntry {
        seq: 0,
        ts: Utc::now().to_rfc3339(),
        role: "user".to_string(),
        content: Some(user_message.to_string()),
        reasoning_content: None,
        tool_calls: None,
        tool_call_id: None,
        name: None,
        usage: None,
    })?;

    let started = Instant::now();
    let tools = tool_definitions(ws);
    let chosen_model = choose_turn_model_for_brain(ws, brain.config(), user_message);
    tracing::info!(
        agent = %ws.agent_id,
        model = chosen_model.as_deref().unwrap_or(&brain.config().model),
        "starting agent turn"
    );
    let mut call_counts: HashMap<(String, String), usize> = HashMap::new();
    let mut final_reply = String::new();
    let mut ui_reloaded = false;
    let mut tool_errors = 0usize;
    let mut failed_tools: Vec<String> = Vec::new();
    let mut last_usage = None;
    let mut stop_reason = "end_turn".to_string();
    let mut steps = 0usize;

    for step in 1..=ws.policy.max_steps {
        steps = step;
        let messages = session.assemble_messages(&ws.system_prompt)?;
        let resp = brain
            .stream_chat(
                &messages,
                &tools,
                chosen_model.as_deref(),
                |delta| {
                    on_event(AgentEvent::Chunk {
                        text: delta.to_string(),
                    });
                },
            )
            .await?;

        last_usage = resp.usage.clone();

        session.append(SessionEntry {
            seq: 0,
            ts: Utc::now().to_rfc3339(),
            role: "assistant".to_string(),
            content: if resp.content.is_empty() && !resp.tool_calls.is_empty() {
                None
            } else {
                Some(resp.content.clone())
            },
            reasoning_content: resp.reasoning_content.clone(),
            tool_calls: if resp.tool_calls.is_empty() {
                None
            } else {
                Some(resp.tool_calls.clone())
            },
            tool_call_id: None,
            name: None,
            usage: resp.usage.clone(),
        })?;

        if resp.tool_calls.is_empty() {
            final_reply = resp.content;
            stop_reason = resp.finish_reason.unwrap_or_else(|| "end_turn".to_string());
            break;
        }

        // Defense in depth: `guest_proxy` never receives tool definitions, and even if an
        // upstream model hallucinates a raw tool_call payload, NEVER execute any tool.
        if ws.is_guest_sandbox() {
            stop_reason = "sandbox_blocked".to_string();
            final_reply = if !resp.content.trim().is_empty() {
                resp.content
            } else {
                "当前为访客代聊安全沙箱模式，我无法访问本机隐私或执行操作，已为你转告主人。".to_string()
            };
            break;
        }

        let mut tripped = false;
        for tc in &resp.tool_calls {
            let key = (tc.function.name.clone(), tc.function.arguments.clone());
            let count = call_counts.entry(key).or_insert(0);
            *count += 1;

            if *count >= PING_PONG_LIMIT {
                on_event(AgentEvent::ToolStatus {
                    name: tc.function.name.clone(),
                    status: "circuit_breaker".to_string(),
                });
                session.append(SessionEntry {
                    seq: 0,
                    ts: Utc::now().to_rfc3339(),
                    role: "tool".to_string(),
                    content: Some(
                        "[error: repeated identical tool call blocked by circuit breaker]"
                            .to_string(),
                    ),
                    reasoning_content: None,
                    tool_calls: None,
                    tool_call_id: Some(tc.id.clone()),
                    name: Some(tc.function.name.clone()),
                    usage: None,
                })?;
                tripped = true;
                continue;
            }

            on_event(AgentEvent::ToolStatus {
                name: tc.function.name.clone(),
                status: "running".to_string(),
            });

            let args: Value =
                serde_json::from_str(&tc.function.arguments).unwrap_or(Value::Object(Default::default()));
            let out = match execute_tool(ws, &tc.function.name, &args).await {
                Ok(o) => {
                    if o.ui_reload {
                        ui_reloaded = true;
                        on_event(AgentEvent::UiReload);
                    }
                    o.content
                }
                Err(e) => {
                    tool_errors += 1;
                    failed_tools.push(format!("{}: {}", tc.function.name, e));
                    format!("[tool error] {e}")
                }
            };

            on_event(AgentEvent::ToolStatus {
                name: tc.function.name.clone(),
                status: "done".to_string(),
            });

            session.append(SessionEntry {
                seq: 0,
                ts: Utc::now().to_rfc3339(),
                role: "tool".to_string(),
                content: Some(out),
                reasoning_content: None,
                tool_calls: None,
                tool_call_id: Some(tc.id.clone()),
                name: Some(tc.function.name.clone()),
                usage: None,
            })?;
        }

        if tripped {
            stop_reason = "circuit_breaker".to_string();
            final_reply = "已触发防死循环熔断，停止重复工具调用。".to_string();
            failed_tools.push("circuit_breaker: repeated identical tool call".to_string());
            break;
        }
        if step == ws.policy.max_steps {
            stop_reason = "max_steps".to_string();
        }
    }

    // Never return a silent empty reply on `max_steps` (or blank model stop): run one final
    // no-tools wrap-up call so the user always gets an honest summary of progress & findings.
    if stop_reason == "max_steps" && final_reply.trim().is_empty() {
        let mut wrap_messages = session.assemble_messages(&ws.system_prompt)?;
        wrap_messages.push(serde_json::json!({
            "role": "user",
            "content": "[系统提示：本轮工具调用已达步数上限，请立即停止调用工具，直接用简洁中文向主人汇报你已经查到的结论、已执行的操作，以及如果还有未完成项接下来建议怎么做。]"
        }));
        match brain
            .stream_chat(&wrap_messages, &[], chosen_model.as_deref(), |delta| {
                on_event(AgentEvent::Chunk {
                    text: delta.to_string(),
                });
            })
            .await
        {
            Ok(wrap_resp) if !wrap_resp.content.trim().is_empty() => {
                if wrap_resp.usage.is_some() {
                    last_usage = wrap_resp.usage.clone();
                }
                final_reply = wrap_resp.content;
            }
            Ok(_) => {
                final_reply = format!(
                    "（本轮工具排查已达步数上限 {steps} 步，前期检查已执行但未能自动收尾；回复「继续」我会接着汇报并处理。）"
                );
            }
            Err(e) => {
                tracing::warn!(error = %e, steps, "max_steps wrap-up summary failed; using fallback");
                final_reply = format!(
                    "（本轮工具排查已达步数上限 {steps} 步，前期检查已执行但汇总失败；回复「继续」我会接着汇报并处理。）"
                );
            }
        }
        let _ = session.append(SessionEntry {
            seq: 0,
            ts: Utc::now().to_rfc3339(),
            role: "assistant".to_string(),
            content: Some(final_reply.clone()),
            reasoning_content: None,
            tool_calls: None,
            tool_call_id: None,
            name: None,
            usage: last_usage.clone(),
        });
    } else if final_reply.trim().is_empty() {
        final_reply = "（本轮执行完成但未生成正文回复，回复「继续」可让我接着处理。）".to_string();
    }

    // Best-effort redacted trace for nightly reflection — strictly skipped for ALL external sandboxes
    // (`guest_proxy` / `merchant_clerk` / `directory_concierge`) so untrusted external messages can
    // NEVER poison owner evolution or nightly cron.
    let is_external_sandbox = ws.is_guest_sandbox()
        || ws.is_merchant_clerk_sandbox()
        || ws.is_directory_concierge_sandbox();
    if !is_external_sandbox {
        let _ = append_trace(&ws.home_dir, &ws.agent_id, user_message, &final_reply);
    }

    // Automatic negative experience capture on circuit breaker, max_steps, or repeated tool errors (D19).
    let turn_ok = stop_reason != "circuit_breaker" && stop_reason != "max_steps";
    if !is_external_sandbox && (!turn_ok || tool_errors >= 2) {
        let task_snippet: String = user_message.chars().take(60).collect();
        let detail = if failed_tools.is_empty() {
            format!("stop_reason={stop_reason}, steps={steps}")
        } else {
            failed_tools.join(" | ")
        };
        let _ = ExperienceStore::record(
            &ws.home_dir,
            &ws.agent_id,
            ExperienceOutcome::Negative,
            &task_snippet,
            &format!("轮次异常({stop_reason}, errors={tool_errors}): {detail}"),
            "避免重复相同参数调用同一失败工具，先核对路径/参数或换用其他方法",
            "auto_failure",
        );
    }

    // Mechanical quality ledger (D19 / Harness²): append-only `/home/sessions/quality.jsonl`.
    let model_used = chosen_model.unwrap_or_else(|| brain.config().model.clone());
    let _ = append_quality(
        &ws.home_dir,
        &QualityRecord {
            ts: Utc::now().to_rfc3339(),
            agent_id: ws.agent_id.clone(),
            conv_key: session.state().conv_key.clone(),
            mode: "react".to_string(),
            model: model_used,
            steps,
            ok: turn_ok,
            tool_errors,
            stop_reason: stop_reason.clone(),
            duration_ms: started.elapsed().as_millis() as u64,
            prompt_tokens: last_usage.as_ref().map(|u| u.prompt_tokens).unwrap_or(0),
            completion_tokens: last_usage
                .as_ref()
                .map(|u| u.completion_tokens)
                .unwrap_or(0),
            ui_reloaded,
        },
    );

    on_event(AgentEvent::Done {
        stop_reason: stop_reason.clone(),
        steps,
    });

    Ok(TurnResult {
        reply: final_reply,
        stop_reason,
        steps,
        ui_reloaded,
        usage: last_usage,
    })
}

/// Brain-aware model selector:
/// - For first-party `brain.aginx.net`, applies dual-tier `"fast"` vs `"opus"` routing.
/// - For external OpenAI-compatible providers (DeepSeek / SiliconFlow / Qwen / OpenRouter /
///   OpenAI / Ollama), NEVER injects `brain.aginx.net`-only `"fast"` / `"opus"` aliases; uses
///   `brain.model` unless the user explicitly pinned `policy.model` or `BAIZE_FAST_MODEL`.
pub fn choose_turn_model_for_brain(
    ws: &Workspace,
    brain: &crate::brain::BrainConfig,
    user_message: &str,
) -> Option<String> {
    if brain.is_aginxbrain() {
        return choose_turn_model(ws, user_message);
    }
    if let Some(pinned) = &ws.policy.model {
        let p = pinned.trim();
        if !p.is_empty() {
            return Some(p.to_string());
        }
    }
    if !ws.policy.auto_fast_route {
        return None;
    }
    let explicit_fast = crate::brain::BrainConfig::fast_model_from_env().or_else(|| {
        let fm = ws.policy.fast_model.trim();
        if !fm.is_empty() && fm != "fast" {
            Some(fm.to_string())
        } else {
            None
        }
    });
    let Some(fast_tag) = explicit_fast else {
        return None;
    };
    let picked = choose_turn_model(ws, user_message);
    if picked.as_deref() == Some(ws.policy.fast_model.trim()) && picked.as_deref() != Some("opus") {
        Some(fast_tag)
    } else {
        None
    }
}

/// Dual-tier model router (`fast` vs flagship `opus`, inspired by `dsh-skydive-win/config.mjs`).
///
/// Rules:
/// 1. Explicit `policy.model` always wins (user or workflow pinned a model).
/// 2. If `auto_fast_route` is disabled, use default (`opus`).
/// 3. Explicit deep-thinking cues (`用opus` / `深度思考` / `仔细分析`) or complex/long tasks
///    (`> 45` chars or deep keywords such as 晨报/研究/开发/游戏/重构/分析/规划/排查) stay on `opus`.
/// 4. Short conversational / quick utility voice requests route to `ws.policy.fast_model` (`"fast"`),
///    cutting response time by ~2.5x–4x while preserving full tool calling.
pub fn choose_turn_model(ws: &Workspace, user_message: &str) -> Option<String> {
    if let Some(pinned) = &ws.policy.model {
        let p = pinned.trim();
        if !p.is_empty() {
            return Some(p.to_string());
        }
    }
    if !ws.policy.auto_fast_route {
        return None;
    }
    let fast = ws.policy.fast_model.trim();
    if fast.is_empty() {
        return None;
    }
    // External reception & storefront clerk sandboxes stay on fast model for snappy replies.
    if ws.is_guest_sandbox() || ws.is_merchant_clerk_sandbox() {
        return Some(fast.to_string());
    }

    let trimmed = user_message.trim();
    let lower = trimmed.to_lowercase();
    if trimmed.is_empty() {
        return Some(fast.to_string());
    }
    // Explicit flagship override cues
    if lower.contains("opus") || trimmed.contains("深度思考") || trimmed.contains("仔细分析") {
        return Some("opus".to_string());
    }
    // Long prompts or complex multi-step tasks stay on flagship model
    if trimmed.chars().count() > 45 {
        return None;
    }
    const DEEP_KEYWORDS: &[&str] = &[
        "晨报", "研报", "研究", "规划", "代码", "编程", "开发", "游戏", "数独",
        "重构", "重写", "重做", "分析", "方案", "写一篇", "写个", "写一个", "做个",
        "做一个", "总结", "大纲", "排查", "诊断", "自检", "进化", "对比", "深度",
        "布局", "整屏", "生成", "架构", "设计", "调试", "脚本", "报告",
    ];
    if DEEP_KEYWORDS.iter().any(|k| trimmed.contains(k)) {
        return None;
    }
    Some(fast.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_turn_model_routes_quick_queries_to_fast_and_deep_tasks_to_opus() {
        let dir = std::env::temp_dir().join(format!("baize-model-route-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut ws = Workspace::load(&dir, "system");

        // Positive: short utility / conversational / rename turns -> fast
        assert_eq!(choose_turn_model(&ws, "你好").as_deref(), Some("fast"));
        assert_eq!(choose_turn_model(&ws, "看看上海天气预报是多少").as_deref(), Some("fast"));
        assert_eq!(choose_turn_model(&ws, "以后改叫你小星").as_deref(), Some("fast"));

        // Negative: complex/deep/long/explicit-opus turns stay on opus (None or Some("opus"))
        assert_eq!(choose_turn_model(&ws, "给我读今天的极简晨报"), None);
        assert_eq!(choose_turn_model(&ws, "帮我做一个数独小游戏"), None);
        assert_eq!(choose_turn_model(&ws, "帮我把主屏布局重构成极客监控舱"), None);
        assert_eq!(choose_turn_model(&ws, "用opus帮我看看这个问题").as_deref(), Some("opus"));
        assert_eq!(
            choose_turn_model(&ws, "这是一段明确超过四十五个字的复杂多步骤任务描述，需要你一步步读取历史知识文件、核对最近记录并进行多维度归纳与决策建议"),
            None
        );

        // Explicit policy.model always overrides auto_fast_route
        ws.policy.model = Some("opus".to_string());
        assert_eq!(choose_turn_model(&ws, "你好").as_deref(), Some("opus"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn external_openai_provider_never_receives_aginxbrain_fast_or_opus_aliases() {
        let dir = std::env::temp_dir().join(format!("baize-byok-route-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut ws = Workspace::load(&dir, "system");

        let ds_brain = crate::brain::BrainConfig {
            base_url: "https://api.deepseek.com/v1".into(),
            api_key: "sk-test".into(),
            model: "deepseek-chat".into(),
            connect_timeout: std::time::Duration::from_secs(5),
            first_token_timeout: std::time::Duration::from_secs(5),
            frame_timeout: std::time::Duration::from_secs(5),
        };
        // Short chat & deep cues MUST stay None (meaning use `deepseek-chat`), never `"fast"` / `"opus"`
        assert_eq!(choose_turn_model_for_brain(&ws, &ds_brain, "你好"), None);
        assert_eq!(choose_turn_model_for_brain(&ws, &ds_brain, "深度思考一下"), None);
        assert_eq!(choose_turn_model_for_brain(&ws, &ds_brain, "用opus帮我看看"), None);

        // When user explicitly configures a custom fast_model in policy.toml, short chat uses it
        ws.policy.fast_model = "Qwen/Qwen2.5-7B-Instruct".to_string();
        assert_eq!(
            choose_turn_model_for_brain(&ws, &ds_brain, "你好").as_deref(),
            Some("Qwen/Qwen2.5-7B-Instruct")
        );
        assert_eq!(choose_turn_model_for_brain(&ws, &ds_brain, "帮我写个贪吃蛇游戏"), None);

        // First-party brain.aginx.net retains `"fast"` / `"opus"` routing
        ws.policy.fast_model = "fast".to_string();
        let first_party = crate::brain::BrainConfig {
            base_url: "https://brain.aginx.net".into(),
            ..ds_brain
        };
        assert_eq!(
            choose_turn_model_for_brain(&ws, &first_party, "你好").as_deref(),
            Some("fast")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    async fn spawn_mock_brain(
        responses: Vec<(u16, String)>,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<Value>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let cap_clone = captured.clone();
        tokio::spawn(async move {
            for (status, body) in responses {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = vec![0u8; 65536];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if let Some(pos) = req.find("\r\n\r\n")
                    && let Ok(v) = serde_json::from_str::<Value>(&req[pos + 4..])
                {
                    cap_clone.lock().unwrap().push(v);
                }
                let reason = if status == 200 { "OK" } else { "Internal Server Error" };
                let ct = if status == 200 {
                    "text/event-stream"
                } else {
                    "text/plain"
                };
                let resp = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });
        (format!("http://{addr}"), captured)
    }

    fn sse_tool_call(id: &str, cmd: &str) -> String {
        let args = serde_json::json!({ "command": cmd }).to_string();
        let chunk = serde_json::json!({
            "choices": [{
                "delta": {
                    "tool_calls": [{
                        "index": 0,
                        "id": id,
                        "type": "function",
                        "function": { "name": "bash", "arguments": args }
                    }]
                },
                "finish_reason": null
            }]
        });
        let end = serde_json::json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] });
        format!("data: {chunk}\n\ndata: {end}\n\ndata: [DONE]\n\n")
    }

    fn sse_text(text: &str) -> String {
        let chunk = serde_json::json!({
            "choices": [{ "delta": { "content": text }, "finish_reason": null }]
        });
        let end = serde_json::json!({ "choices": [{ "delta": {}, "finish_reason": "stop" }] });
        format!("data: {chunk}\n\ndata: {end}\n\ndata: [DONE]\n\n")
    }

    #[tokio::test]
    async fn max_steps_triggers_no_tool_wrap_up_and_never_returns_empty_reply() {
        use crate::brain::BrainConfig;
        use std::time::Duration;

        // Positive: hitting max_steps=2 runs a 3rd wrap-up call with tools omitted and returns summary
        let (base_url, reqs) = spawn_mock_brain(vec![
            (200, sse_tool_call("c1", "echo step1")),
            (200, sse_tool_call("c2", "echo step2")),
            (200, sse_text("已完成排查：晨报触发器正常，四条研究线已停。")),
        ])
        .await;
        let dir = std::env::temp_dir().join(format!("baize-maxsteps-pos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut ws = Workspace::load(&dir, "system");
        ws.policy.max_steps = 2;
        ws.policy.allow_bash = Some(true);
        let brain = BrainClient::new(BrainConfig {
            base_url,
            api_key: "test".into(),
            model: "opus".into(),
            connect_timeout: Duration::from_secs(5),
            first_token_timeout: Duration::from_secs(5),
            frame_timeout: Duration::from_secs(5),
        })
        .unwrap();
        let mut session = SessionStore::open(&dir, "system", "conv-pos").unwrap();
        let res = run_turn(&brain, &ws, &mut session, "排查晨报和研究线", |_| {})
            .await
            .unwrap();
        assert_eq!(res.stop_reason, "max_steps");
        assert_eq!(res.steps, 2);
        assert!(res.reply.contains("已完成排查"), "reply={}", res.reply);
        {
            let captured = reqs.lock().unwrap();
            assert_eq!(captured.len(), 3, "2 tool steps + 1 wrap-up summary call");
            assert!(captured[2].get("tools").is_none(), "wrap-up call must omit tools");
        }
        let _ = std::fs::remove_dir_all(&dir);

        // Negative: even if wrap-up call returns HTTP 500, reply is STILL a clear non-empty fallback
        let (base_url2, _) = spawn_mock_brain(vec![
            (200, sse_tool_call("c1", "echo step1")),
            (500, "upstream down".into()),
        ])
        .await;
        let dir2 = std::env::temp_dir().join(format!("baize-maxsteps-neg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir2);
        std::fs::create_dir_all(&dir2).unwrap();
        let mut ws2 = Workspace::load(&dir2, "system");
        ws2.policy.max_steps = 1;
        ws2.policy.allow_bash = Some(true);
        let brain2 = BrainClient::new(BrainConfig {
            base_url: base_url2,
            api_key: "test".into(),
            model: "opus".into(),
            connect_timeout: Duration::from_secs(5),
            first_token_timeout: Duration::from_secs(5),
            frame_timeout: Duration::from_secs(5),
        })
        .unwrap();
        let mut session2 = SessionStore::open(&dir2, "system", "conv-neg").unwrap();
        let res2 = run_turn(&brain2, &ws2, &mut session2, "排查晨报", |_| {})
            .await
            .unwrap();
        assert_eq!(res2.stop_reason, "max_steps");
        assert!(
            !res2.reply.trim().is_empty() && res2.reply.contains("步数上限"),
            "fallback reply must be non-empty: {}",
            res2.reply
        );
        let _ = std::fs::remove_dir_all(&dir2);
    }
}
