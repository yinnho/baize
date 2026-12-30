//! 刀B：装配策略 = 数据件（~/.aginx/agents/<id>/policy.toml）
//!
//! 缺省 enabled=false → 老 --resume 行为，向后兼容。

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// `[conversation]` 段——装配窗与摘要腿全是数据不是代码。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationPolicy {
    /// 缺省 false = 老 --resume 行为
    #[serde(default)]
    pub enabled: bool,
    /// 滚动窗最多保留的原文轮数（一轮 = user+assistant 对，按消息条计数）
    #[serde(default = "default_window_turns")]
    pub window_turns: usize,
    /// 滚动窗字节预算（UTF-8）
    #[serde(default = "default_window_bytes")]
    pub window_bytes: usize,
    /// 触发后台摘要的字节阈值（log 累计原文）
    #[serde(default = "default_compact_trigger_bytes")]
    pub compact_trigger_bytes: usize,
    /// 摘要腿 agent id（复用 PromptAdapter；gateway 零思考）
    #[serde(default = "default_summarizer_agent")]
    pub summarizer_agent: String,
    /// 摘要提示模板（数据件；`{transcript}` 占位）
    #[serde(default = "default_summary_template")]
    pub summary_template: String,
}

fn default_window_turns() -> usize { 8 }
fn default_window_bytes() -> usize { 32768 }
fn default_compact_trigger_bytes() -> usize { 49152 }
fn default_summarizer_agent() -> String { "claude".into() }
fn default_summary_template() -> String {
    "请用不超过 200 字中文摘要下面这段对话的要点，只输出摘要正文：\n\n{transcript}".into()
}

impl Default for ConversationPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            window_turns: default_window_turns(),
            window_bytes: default_window_bytes(),
            compact_trigger_bytes: default_compact_trigger_bytes(),
            summarizer_agent: default_summarizer_agent(),
            summary_template: default_summary_template(),
        }
    }
}

#[derive(Debug, Deserialize, Default)]
struct PolicyFile {
    #[serde(default)]
    conversation: ConversationPolicy,
}

/// 读 `~/.aginx/agents/<agent_id>/policy.toml`；缺文件/缺段 → 缺省（enabled=false）。
pub fn load_for_agent(agent_id: &str) -> ConversationPolicy {
    let path = policy_path(agent_id);
    load_from_path(&path)
}

pub fn policy_path(agent_id: &str) -> PathBuf {
    crate::config::agents_dir().join(agent_id).join("policy.toml")
}

pub fn load_from_path(path: &std::path::Path) -> ConversationPolicy {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return ConversationPolicy::default();
    };
    match toml::from_str::<PolicyFile>(&raw) {
        Ok(f) => f.conversation,
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "policy.toml parse failed — using defaults");
            ConversationPolicy::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn missing_file_is_disabled() {
        let p = load_from_path(std::path::Path::new("/no/such/policy.toml"));
        assert!(!p.enabled);
        assert_eq!(p.window_turns, 8);
    }

    #[test]
    fn parses_conversation_section() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("policy.toml");
        let mut f = std::fs::File::create(&path).unwrap();
        writeln!(
            f,
            r#"
[conversation]
enabled = true
window_turns = 4
window_bytes = 1024
compact_trigger_bytes = 2048
summarizer_agent = "grok"
summary_template = "SUM: {{transcript}}"
"#
        )
        .unwrap();
        let p = load_from_path(&path);
        assert!(p.enabled);
        assert_eq!(p.window_turns, 4);
        assert_eq!(p.window_bytes, 1024);
        assert_eq!(p.compact_trigger_bytes, 2048);
        assert_eq!(p.summarizer_agent, "grok");
        assert!(p.summary_template.contains("{transcript}"));
    }
}
