//! 对话史存储：append-only log.jsonl + state.json（摘要层 / 窗头）。
//!
//! 路径：`~/.aginx/conversations/<key>/`
//! 归档不删律：log 只增不删；窗外原文留档，语义进 turnSummaries。

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use super::policy::ConversationPolicy;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    System,
}

impl Role {
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::System => "system",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub role: Role,
    pub content: String,
    pub ts: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TurnSummary {
    pub text: String,
    /// 摘要覆盖到的 log 条下标（不含）；窗头可与此对齐
    pub upto_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConversationState {
    #[serde(default, rename = "turnSummaries")]
    pub turn_summaries: Vec<TurnSummary>,
    /// 滚动窗起点（log 下标）；之前的原文仍在 log，装配只取 summaries + [head..]
    #[serde(default)]
    pub window_head: usize,
}

pub struct ConversationStore {
    root: PathBuf,
}

impl ConversationStore {
    pub fn open(key: &str) -> Result<Self, String> {
        validate_key(key)?;
        let root = conversations_dir().join(key);
        fs::create_dir_all(&root).map_err(|e| format!("mkdir conversations: {e}"))?;
        Ok(Self { root })
    }

    #[cfg(test)]
    pub fn open_at(root: PathBuf) -> Self {
        fs::create_dir_all(&root).ok();
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn log_path(&self) -> PathBuf {
        self.root.join("log.jsonl")
    }

    fn state_path(&self) -> PathBuf {
        self.root.join("state.json")
    }

    pub fn load_state(&self) -> ConversationState {
        let Ok(raw) = fs::read_to_string(self.state_path()) else {
            return ConversationState::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save_state(&self, state: &ConversationState) -> Result<(), String> {
        let raw = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
        fs::write(self.state_path(), raw).map_err(|e| format!("write state.json: {e}"))
    }

    pub fn read_log(&self) -> Result<Vec<LogEntry>, String> {
        let path = self.log_path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let f = fs::File::open(&path).map_err(|e| format!("open log: {e}"))?;
        let mut out = Vec::new();
        for (i, line) in BufReader::new(f).lines().enumerate() {
            let line = line.map_err(|e| format!("read log line {i}: {e}"))?;
            if line.trim().is_empty() {
                continue;
            }
            let entry: LogEntry = serde_json::from_str(&line)
                .map_err(|e| format!("parse log line {i}: {e}"))?;
            out.push(entry);
        }
        Ok(out)
    }

    pub fn append(&self, role: Role, content: &str) -> Result<(), String> {
        let entry = LogEntry {
            role,
            content: content.to_string(),
            ts: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        };
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log_path())
            .map_err(|e| format!("open log for append: {e}"))?;
        let line = serde_json::to_string(&entry).map_err(|e| e.to_string())?;
        writeln!(f, "{line}").map_err(|e| format!("append log: {e}"))?;
        Ok(())
    }

    /// 原文累计字节（用于 compact 触发）；只计 window_head 之后亦可，
    /// 这里计全量——阈值对照「对话越滚越大」的病灶。
    pub fn log_bytes(&self) -> u64 {
        fs::metadata(self.log_path()).map(|m| m.len()).unwrap_or(0)
    }

    /// 是否该触发后台摘要（答完再压，不吃当轮延迟）。
    pub fn needs_compact(&self, policy: &ConversationPolicy) -> bool {
        self.log_bytes() as usize >= policy.compact_trigger_bytes
    }
}

pub fn conversations_dir() -> PathBuf {
    crate::config::data_dir().join("conversations")
}

/// 对话键校验：防路径穿越；微信 sender_id 等实际键多为数字/字母。
pub fn validate_key(key: &str) -> Result<(), String> {
    if key.is_empty() || key.len() > 128 {
        return Err("Invalid conversation key: empty or too long".into());
    }
    if key.contains('/') || key.contains('\\') || key.contains("..") || key.starts_with('.') {
        return Err("Invalid conversation key: path-unsafe".into());
    }
    if !key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '@' || c == '.')
    {
        return Err(
            "Invalid conversation key: only alphanumeric, - _ @ . allowed".into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_only_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConversationStore::open_at(dir.path().to_path_buf());
        store.append(Role::User, "hi").unwrap();
        store.append(Role::Assistant, "hello").unwrap();
        let log = store.read_log().unwrap();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].role, Role::User);
        assert_eq!(log[1].content, "hello");
        // 再 append 不丢旧
        store.append(Role::User, "again").unwrap();
        assert_eq!(store.read_log().unwrap().len(), 3);
    }

    #[test]
    fn reject_path_traversal_key() {
        assert!(validate_key("../x").is_err());
        assert!(validate_key("a/b").is_err());
        assert!(validate_key("wx_user_1").is_ok());
    }
}
