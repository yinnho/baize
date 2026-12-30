//! 刀A：机械装配——人格（引擎自读）+ 摘要层 + 滚动窗 + 当前消息 → 扁平 stdin。
//!
//! Gateway 零生成：只做字符串拼接与字节预算裁剪。

use super::policy::ConversationPolicy;
use super::store::{ConversationState, ConversationStore, LogEntry};

/// 装配一条扁平消息（喂引擎 stdin）。
pub fn assemble(
    store: &ConversationStore,
    policy: &ConversationPolicy,
    current_message: &str,
) -> Result<String, String> {
    let state = store.load_state();
    let log = store.read_log()?;
    Ok(assemble_from(&state, &log, policy, current_message))
}

pub fn assemble_from(
    state: &ConversationState,
    log: &[LogEntry],
    policy: &ConversationPolicy,
    current_message: &str,
) -> String {
    let mut parts: Vec<String> = Vec::new();

    // 摘要层（早轮语义）
    if !state.turn_summaries.is_empty() {
        let mut block = String::from("## 早轮摘要\n");
        for s in &state.turn_summaries {
            if !s.text.trim().is_empty() {
                block.push_str(s.text.trim());
                block.push('\n');
            }
        }
        parts.push(block);
    }

    // 滚动窗：从 window_head 起取尾部，受 window_turns / window_bytes 约束
    let window = select_window(log, state.window_head, policy);
    if !window.is_empty() {
        let mut block = String::from("## 近轮原文\n");
        for e in &window {
            block.push_str(e.role.as_str());
            block.push_str(": ");
            block.push_str(&e.content);
            block.push('\n');
        }
        parts.push(block);
    }

    // 当前消息
    parts.push(format!("## 当前消息\nuser: {current_message}\n"));

    parts.join("\n")
}

/// 从 log[head..] 取尾部窗口：先按条数上限，再按字节预算丢最老完整条。
fn select_window(
    log: &[LogEntry],
    head: usize,
    policy: &ConversationPolicy,
) -> Vec<LogEntry> {
    let slice = if head >= log.len() {
        &[][..]
    } else {
        &log[head..]
    };
    if slice.is_empty() {
        return Vec::new();
    }

    // 先按 turns：一对 ≈ 2 条；window_turns 指「轮」→ 条数上限 = turns*2
    let max_entries = policy.window_turns.saturating_mul(2).max(1);
    let start = slice.len().saturating_sub(max_entries);
    let mut window: Vec<LogEntry> = slice[start..].to_vec();

    // 再按字节预算从头部丢
    let budget = policy.window_bytes.max(1);
    while window.len() > 1 {
        let size: usize = window.iter().map(|e| e.content.len() + 8).sum();
        if size <= budget {
            break;
        }
        window.remove(0);
    }
    // 单条超预算也保留最后一条（当前语境不能空窗）
    if window.len() == 1 && window[0].content.len() > budget {
        let c = &window[0].content;
        let truncated = truncate_bytes(c, budget);
        window[0].content = truncated;
    }
    window
}

fn truncate_bytes(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max.min(s.len());
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

/// 估计装配产物字节（验收：20 轮后 ≤64KB）。
pub fn assembled_bytes(assembled: &str) -> usize {
    assembled.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::store::{Role, TurnSummary};

    fn entry(role: Role, content: &str) -> LogEntry {
        LogEntry {
            role,
            content: content.into(),
            ts: "2026-10-29T00:00:00Z".into(),
        }
    }

    #[test]
    fn window_respects_turn_and_byte_budget() {
        let policy = ConversationPolicy {
            enabled: true,
            window_turns: 2,
            window_bytes: 10_000,
            ..ConversationPolicy::default()
        };
        let mut log = Vec::new();
        for i in 0..10 {
            log.push(entry(Role::User, &format!("u{i}")));
            log.push(entry(Role::Assistant, &format!("a{i}")));
        }
        let state = ConversationState::default();
        let msg = assemble_from(&state, &log, &policy, "now");
        // 只含近 2 轮（4 条）+ 当前
        assert!(msg.contains("u8"));
        assert!(msg.contains("u9"));
        assert!(!msg.contains("u0:"));
        assert!(msg.contains("当前消息"));
        assert!(msg.contains("now"));
    }

    #[test]
    fn summaries_prepended() {
        let policy = ConversationPolicy {
            enabled: true,
            window_turns: 1,
            window_bytes: 10_000,
            ..ConversationPolicy::default()
        };
        let state = ConversationState {
            turn_summaries: vec![TurnSummary {
                text: "用户在问天气".into(),
                upto_index: 4,
            }],
            window_head: 4,
        };
        let log = vec![
            entry(Role::User, "old"),
            entry(Role::Assistant, "old-a"),
            entry(Role::User, "old2"),
            entry(Role::Assistant, "old2-a"),
            entry(Role::User, "near"),
            entry(Role::Assistant, "near-a"),
        ];
        let msg = assemble_from(&state, &log, &policy, "q");
        assert!(msg.contains("早轮摘要"));
        assert!(msg.contains("用户在问天气"));
        assert!(msg.contains("near"));
        assert!(!msg.contains("old2"));
    }

    #[test]
    fn twenty_turns_stay_under_64kb() {
        let policy = ConversationPolicy {
            enabled: true,
            window_turns: 8,
            window_bytes: 32768,
            ..ConversationPolicy::default()
        };
        let mut log = Vec::new();
        for i in 0..20 {
            // 每条 ~1KB，全量远超 64KB；装配应被窗裁住
            log.push(entry(Role::User, &"U".repeat(1000)));
            log.push(entry(Role::Assistant, &format!("A{i}-{}", "x".repeat(1000))));
        }
        let state = ConversationState {
            turn_summaries: vec![TurnSummary {
                text: "早期讨论摘要".into(),
                upto_index: 24,
            }],
            window_head: 24, // 丢最老 12 轮
        };
        let msg = assemble_from(&state, &log, &policy, &"q".repeat(100));
        assert!(
            assembled_bytes(&msg) <= 64 * 1024,
            "assembled {} bytes > 64KB",
            assembled_bytes(&msg)
        );
    }
}
