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
                ws.policy.model.as_deref(),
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

    // Best-effort redacted trace for nightly reflection.
    let _ = append_trace(&ws.home_dir, &ws.agent_id, user_message, &final_reply);

    // Automatic negative experience capture on circuit breaker, max_steps, or repeated tool errors (D19).
    let turn_ok = stop_reason != "circuit_breaker" && stop_reason != "max_steps";
    if !turn_ok || tool_errors >= 2 {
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
    let model_used = ws
        .policy
        .model
        .clone()
        .unwrap_or_else(|| brain.config().model.clone());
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
