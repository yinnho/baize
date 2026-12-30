//! 答完再压：过阈值后把窗外原文收成 turnSummaries，推进 window_head。
//!
//! 摘要优先走机械压缩（零生成，gateway 宪法：零思考）；
//! `summarizer_agent` 留给上层在有引擎时可另 spawn（本模块不拉进程）。

use super::policy::ConversationPolicy;
use super::store::{ConversationState, ConversationStore, LogEntry, Role, TurnSummary};

/// 同步机械压缩：把 `[window_head .. new_head)` 收成一条摘要，推进窗头。
/// 返回 Some(摘要文本) 表示压过；None = 无需或不足一对。
pub fn compact_mechanical(
    store: &ConversationStore,
    policy: &ConversationPolicy,
) -> Result<Option<String>, String> {
    let log = store.read_log()?;
    let mut state = store.load_state();
    let result = compact_state(&mut state, &log, policy);
    if result.is_some() {
        store.save_state(&state)?;
    }
    Ok(result)
}

pub fn compact_state(
    state: &mut ConversationState,
    log: &[LogEntry],
    policy: &ConversationPolicy,
) -> Option<String> {
    if log.len() <= state.window_head {
        return None;
    }
    // 目标：窗外保留 window_turns*2 条原文；更早的收进摘要
    let keep = policy.window_turns.saturating_mul(2).max(2);
    if log.len() <= keep {
        return None;
    }
    let new_head = log.len() - keep;
    if new_head <= state.window_head {
        return None;
    }
    let slice = &log[state.window_head..new_head];
    if slice.is_empty() {
        return None;
    }
    let text = mechanical_summary(slice);
    state.turn_summaries.push(TurnSummary {
        text: text.clone(),
        upto_index: new_head,
    });
    state.window_head = new_head;
    Some(text)
}

fn mechanical_summary(entries: &[LogEntry]) -> String {
    let mut user_bits = Vec::new();
    let mut asst_bits = Vec::new();
    for e in entries {
        let snip = snip(&e.content, 80);
        match e.role {
            Role::User => user_bits.push(snip),
            Role::Assistant => asst_bits.push(snip),
            Role::System => {}
        }
    }
    format!(
        "（机械摘要 {} 条）用户侧重：{}｜回复侧重：{}",
        entries.len(),
        join_limited(&user_bits, 240),
        join_limited(&asst_bits, 240)
    )
}

fn snip(s: &str, max: usize) -> String {
    let t = s.trim();
    if t.len() <= max {
        return t.to_string();
    }
    let mut end = max;
    while end > 0 && !t.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &t[..end])
}

fn join_limited(parts: &[String], max: usize) -> String {
    if parts.is_empty() {
        return "（无）".into();
    }
    let joined = parts.join(" / ");
    snip(&joined, max)
}

/// 渲染摘要提示（供上层 spawn summarizer_agent 时使用）。
#[allow(dead_code)]
pub fn render_summary_prompt(policy: &ConversationPolicy, transcript: &str) -> String {
    policy.summary_template.replace("{transcript}", transcript)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::store::Role;

    #[test]
    fn advances_window_head_and_keeps_log_intact() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConversationStore::open_at(dir.path().to_path_buf());
        for i in 0..12 {
            store.append(Role::User, &format!("u{i}")).unwrap();
            store.append(Role::Assistant, &format!("a{i}")).unwrap();
        }
        let policy = ConversationPolicy {
            enabled: true,
            window_turns: 2,
            window_bytes: 32768,
            compact_trigger_bytes: 1, // force
            ..ConversationPolicy::default()
        };
        let before = store.read_log().unwrap().len();
        let summary = compact_mechanical(&store, &policy).unwrap();
        assert!(summary.is_some());
        // 归档不删
        assert_eq!(store.read_log().unwrap().len(), before);
        let state = store.load_state();
        assert!(state.window_head > 0);
        assert!(!state.turn_summaries.is_empty());
    }
}
