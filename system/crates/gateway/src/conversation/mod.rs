//! Harness 聊天面：无状态逐轮装配 + 策略数据件 + 质量账/粘性表。
//!
//! 真源设计：`baize/docs/HARNESS.md`。本模块是生态仓落点（刀A/B/C）。

pub mod assemble;
pub mod compact;
pub mod policy;
pub mod quality;
pub mod routes;
pub mod store;

pub use assemble::{assemble, assembled_bytes};
pub use compact::compact_mechanical;
pub use policy::{load_for_agent, ConversationPolicy};
pub use quality::record_turn as record_quality;
pub use routes::load as load_routes;
#[allow(unused_imports)]
pub use routes::Routes;
pub use store::{validate_key, ConversationStore, Role};

/// 一轮结束后的回收件（handler/adapter 接线用）。
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct TurnReport {
    pub ok: bool,
    pub assistant_text: String,
    pub session_id: Option<String>,
    pub cost_usd: Option<f64>,
    pub duration_ms: Option<u64>,
    pub num_turns: Option<u64>,
}

/// 对话键在场且该 agent 的 policy.enabled=true → 走装配面。
pub fn conversation_mode(agent_id: &str, conversation_key: Option<&str>) -> Option<(String, ConversationPolicy)> {
    let key = conversation_key.map(str::trim).filter(|s| !s.is_empty())?;
    if let Err(e) = validate_key(key) {
        tracing::warn!(key = %key, error = %e, "conversation key rejected");
        return None;
    }
    let policy = load_for_agent(agent_id);
    if !policy.enabled {
        return None;
    }
    Some((key.to_string(), policy))
}

/// 装配当前消息；失败时回退为原始 message（并打日志）。
pub fn prepare_prompt(
    agent_id: &str,
    conversation_key: &str,
    policy: &ConversationPolicy,
    user_message: &str,
) -> Result<(String, ConversationStore), String> {
    let store = ConversationStore::open(conversation_key)?;
    let assembled = assemble(&store, policy, user_message)?;
    tracing::info!(
        agent = %agent_id,
        conversation = %conversation_key,
        assembled_bytes = assembled_bytes(&assembled),
        "conversation assemble"
    );
    Ok((assembled, store))
}

/// 成功轮：user/assistant 入 log；过阈值则机械压缩；记质量账。
pub fn after_turn(
    store: &ConversationStore,
    policy: &ConversationPolicy,
    agent_id: &str,
    user_message: &str,
    report: &TurnReport,
    task_class: &str,
) {
    if let Err(e) = store.append(Role::User, user_message) {
        tracing::warn!(error = %e, "conversation append user failed");
    }
    if report.ok {
        if let Err(e) = store.append(Role::Assistant, &report.assistant_text) {
            tracing::warn!(error = %e, "conversation append assistant failed");
        }
    }
    if store.needs_compact(policy) {
        match compact_mechanical(store, policy) {
            Ok(Some(s)) => tracing::info!(
                conversation = %store.root().display(),
                summary_chars = s.len(),
                "conversation compacted"
            ),
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "conversation compact failed"),
        }
    }
    record_quality(
        agent_id,
        task_class,
        report.ok,
        report.duration_ms,
        report.cost_usd,
    );
}
