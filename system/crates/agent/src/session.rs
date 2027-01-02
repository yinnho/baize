//! File-based append-only session storage under `/home/sessions/<agent>/<conv>/`.
//!
//! Enforces the four mechanical invariants from NATIVE-AGENT.md:
//! 1. Append-only `log.jsonl` + window pointer `state.json`.
//! 2. Historical `reasoning_content` is stripped when assembling LLM `messages[]`.
//! 3. Orphan `tool_calls` without matching `role: "tool"` are auto-repaired before dispatch.
//! 4. Window head advancement always stops on a `role == "user"` boundary.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::Utc;
use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::brain::{ToolCall, Usage};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionEntry {
    pub seq: u64,
    pub ts: String,
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnSummary {
    pub upto_seq: u64,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionState {
    pub version: u32,
    pub agent_id: String,
    pub conv_key: String,
    pub window_head_seq: u64,
    pub last_seq: u64,
    #[serde(default)]
    pub turn_summaries: Vec<TurnSummary>,
    pub total_turns: u64,
    pub updated_at: String,
}

pub struct SessionStore {
    dir: PathBuf,
    state: SessionState,
}

impl SessionStore {
    pub fn open(home_dir: &Path, agent_id: &str, conv_key: &str) -> Result<Self> {
        let safe_agent = sanitize_key(agent_id);
        let safe_conv = sanitize_key(conv_key);
        let dir = home_dir.join("sessions").join(&safe_agent).join(&safe_conv);
        fs::create_dir_all(&dir)
            .with_context(|| format!("failed to create session dir {}", dir.display()))?;

        let state_path = dir.join("state.json");
        let state = if state_path.exists() {
            fs::read_to_string(&state_path)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_else(|| new_state(agent_id, conv_key))
        } else {
            new_state(agent_id, conv_key)
        };

        Ok(Self { dir, state })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn state(&self) -> &SessionState {
        &self.state
    }

    pub fn log_path(&self) -> PathBuf {
        self.dir.join("log.jsonl")
    }

    pub fn append(&mut self, mut entry: SessionEntry) -> Result<SessionEntry> {
        self.state.last_seq += 1;
        entry.seq = self.state.last_seq;
        if entry.ts.is_empty() {
            entry.ts = Utc::now().to_rfc3339();
        }
        if entry.role == "user" {
            self.state.total_turns += 1;
        }
        self.state.updated_at = entry.ts.clone();

        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log_path())?;
        let line = serde_json::to_string(&entry)?;
        writeln!(f, "{line}")?;
        self.save_state()?;
        Ok(entry)
    }

    pub fn read_all(&self) -> Result<Vec<SessionEntry>> {
        let p = self.log_path();
        if !p.exists() {
            return Ok(Vec::new());
        }
        let f = fs::File::open(p)?;
        let mut reader = BufReader::new(f);
        let mut out = Vec::new();
        let mut raw = Vec::new();
        loop {
            raw.clear();
            let n = reader.read_until(b'\n', &mut raw)?;
            if n == 0 {
                break;
            }
            let line = String::from_utf8_lossy(&raw);
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(entry) = serde_json::from_str::<SessionEntry>(trimmed) {
                out.push(entry);
            }
        }
        Ok(out)
    }

    /// Detect and repair any orphan `assistant(tool_calls)` that lack matching `role: "tool"`
    /// replies (e.g. after a crash or power loss). Persists synthetic tool error entries to disk.
    pub fn repair_orphans(&mut self) -> Result<usize> {
        let entries = self.read_all()?;
        let missing_ids = find_orphan_tool_call_ids(&entries);
        let count = missing_ids.len();
        for (id, name) in missing_ids {
            self.append(SessionEntry {
                seq: 0,
                ts: Utc::now().to_rfc3339(),
                role: "tool".to_string(),
                content: Some("[error: previous turn interrupted]".to_string()),
                reasoning_content: None,
                tool_calls: None,
                tool_call_id: Some(id),
                name: Some(name),
                usage: None,
            })?;
        }
        Ok(count)
    }

    /// Assemble OpenAI `messages[]` for the LLM:
    /// - system prompt (+ turn summaries if any)
    /// - active window entries (`seq >= window_head_seq`) with historical `reasoning_content` stripped
    pub fn assemble_messages(&self, system_prompt: &str) -> Result<Vec<Value>> {
        let mut sys = system_prompt.to_string();
        if !self.state.turn_summaries.is_empty() {
            sys.push_str("\n\n## CONVERSATION SUMMARY\n");
            for s in &self.state.turn_summaries {
                if !s.summary.trim().is_empty() {
                    sys.push_str("\n- ");
                    sys.push_str(s.summary.trim());
                }
            }
        }

        let mut msgs = vec![serde_json::json!({
            "role": "system",
            "content": sys,
        })];

        let entries = self.read_all()?;
        for e in entries
            .into_iter()
            .filter(|e| e.seq >= self.state.window_head_seq)
        {
            let msg = entry_to_openai_message(&e);
            // Coalesce consecutive user messages left by interrupted/restarted turns
            // so strict OpenAI/Anthropic upstreams never reject or stall on user->user.
            if msg["role"] == "user"
                && let Some(prev) = msgs.last_mut()
                    && prev["role"] == "user" {
                        let prev_txt = prev["content"].as_str().unwrap_or("");
                        let cur_txt = msg["content"].as_str().unwrap_or("");
                        if prev_txt == cur_txt {
                            continue;
                        }
                        prev["content"] = Value::String(format!("{prev_txt}\n{cur_txt}"));
                        continue;
                    }
            msgs.push(msg);
        }
        Ok(msgs)
    }

    /// Advance `window_head_seq` to retain at most `retain_turns` user turns,
    /// always snapping to a `role == "user"` boundary so tool chains are never split.
    pub fn trim_window_to_user_boundary(&mut self, retain_turns: usize) -> Result<bool> {
        let entries = self.read_all()?;
        let user_seqs: Vec<u64> = entries
            .iter()
            .filter(|e| e.role == "user" && e.seq >= self.state.window_head_seq)
            .map(|e| e.seq)
            .collect();
        if user_seqs.len() <= retain_turns || retain_turns == 0 {
            return Ok(false);
        }
        let new_head = user_seqs[user_seqs.len() - retain_turns];
        if new_head > self.state.window_head_seq {
            self.state.window_head_seq = new_head;
            self.save_state()?;
            return Ok(true);
        }
        Ok(false)
    }

    fn save_state(&self) -> Result<()> {
        let p = self.dir.join("state.json");
        let tmp = self.dir.join("state.json.tmp");
        let json = serde_json::to_string_pretty(&self.state)?;
        fs::write(&tmp, json)?;
        fs::rename(tmp, p)?;
        Ok(())
    }
}

fn new_state(agent_id: &str, conv_key: &str) -> SessionState {
    SessionState {
        version: 1,
        agent_id: agent_id.to_string(),
        conv_key: conv_key.to_string(),
        window_head_seq: 1,
        last_seq: 0,
        turn_summaries: Vec::new(),
        total_turns: 0,
        updated_at: Utc::now().to_rfc3339(),
    }
}

fn sanitize_key(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "default".to_string()
    } else {
        cleaned
    }
}

/// Find `(tool_call_id, tool_name)` pairs that appear in `assistant.tool_calls`
/// without any subsequent `role: "tool"` reply.
pub fn find_orphan_tool_call_ids(entries: &[SessionEntry]) -> Vec<(String, String)> {
    let answered: HashSet<&str> = entries
        .iter()
        .filter(|e| e.role == "tool")
        .filter_map(|e| e.tool_call_id.as_deref())
        .collect();

    let mut orphans = Vec::new();
    for e in entries {
        if e.role == "assistant"
            && let Some(tcs) = &e.tool_calls {
                for tc in tcs {
                    if !answered.contains(tc.id.as_str()) {
                        orphans.push((tc.id.clone(), tc.function.name.clone()));
                    }
                }
            }
    }
    orphans
}

/// Convert a stored entry into an OpenAI Chat message, intentionally stripping
/// historical `reasoning_content` per NATIVE-AGENT.md §4.2 invariant 2.
fn entry_to_openai_message(e: &SessionEntry) -> Value {
    match e.role.as_str() {
        "assistant" => {
            let mut obj = serde_json::json!({
                "role": "assistant",
                "content": e.content,
            });
            if let Some(tcs) = &e.tool_calls
                && !tcs.is_empty() {
                    obj["tool_calls"] = serde_json::to_value(tcs).unwrap_or(Value::Null);
                }
            obj
        }
        "tool" => serde_json::json!({
            "role": "tool",
            "tool_call_id": e.tool_call_id.clone().unwrap_or_default(),
            "name": e.name.clone().unwrap_or_default(),
            "content": e.content.clone().unwrap_or_default(),
        }),
        _ => serde_json::json!({
            "role": e.role,
            "content": e.content.clone().unwrap_or_default(),
        }),
    }
}

/// Redact secret-like key=value, JSON `"key": "val"`, Bearer, and known token prefixes before writing to `/home/traces/`.
pub fn redact_secrets(input: &str) -> String {
    static RE_KV: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static RE_BEARER: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re_kv = RE_KV.get_or_init(|| {
        Regex::new(
            r#"(?i)(["']?(?:api[_-]?key|secret|token|password|psk|authorization)["']?\s*[:=]\s*["']?)(?:Bearer\s+)?[^\s"',;}\]]+"#,
        )
        .expect("valid kv redaction regex")
    });
    let re_bearer = RE_BEARER.get_or_init(|| {
        Regex::new(r#"(?i)\b(Bearer\s+|sk-(?:ant-|proj-)?|ghp_|gho_|xox[baprs]-)[A-Za-z0-9._/+=-]{10,}"#)
            .expect("valid bearer redaction regex")
    });
    let s1 = re_kv.replace_all(input, "${1}«REDACTED»");
    re_bearer.replace_all(&s1, "${1}«REDACTED»").into_owned()
}

/// Append a redacted turn record to `/home/traces/YYYY-MM-DD-agent.md`.
pub fn append_trace(home_dir: &Path, agent_id: &str, user_msg: &str, reply: &str) -> Result<()> {
    let traces_dir = home_dir.join("traces");
    fs::create_dir_all(&traces_dir)?;
    let day = Utc::now().format("%Y-%m-%d");
    let path = traces_dir.join(format!("{day}-agent.md"));
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(
        f,
        "### [{}] {}\n- user: {}\n- assistant: {}\n",
        Utc::now().format("%H:%M:%SZ"),
        agent_id,
        redact_secrets(user_msg).replace('\n', " "),
        redact_secrets(reply).replace('\n', " ")
    )?;
    Ok(())
}

/// Mechanical quality ledger entry appended to `/home/sessions/quality.jsonl` (D19 / Harness²).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityRecord {
    pub ts: String,
    pub agent_id: String,
    pub conv_key: String,
    pub mode: String,
    pub model: String,
    pub steps: usize,
    pub ok: bool,
    pub tool_errors: usize,
    pub stop_reason: String,
    pub duration_ms: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub ui_reloaded: bool,
}

pub fn quality_log_path(home_dir: &Path) -> PathBuf {
    home_dir.join("sessions").join("quality.jsonl")
}

pub fn append_quality(home_dir: &Path, rec: &QualityRecord) -> Result<()> {
    let path = quality_log_path(home_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{}", serde_json::to_string(rec)?)?;
    Ok(())
}

pub fn count_quality_records(home_dir: &Path) -> usize {
    let path = quality_log_path(home_dir);
    let Ok(f) = fs::File::open(path) else {
        return 0;
    };
    BufReader::new(f)
        .lines()
        .map_while(Result::ok)
        .filter(|l| !l.trim().is_empty())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_read_all_and_open_survive_corrupt_utf8_and_bad_state_json() {
        let dir = std::env::temp_dir().join(format!("baize-sess-utf8-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut store = SessionStore::open(&dir, "system", "phone").unwrap();
        store
            .append(SessionEntry {
                seq: 0,
                ts: String::new(),
                role: "user".into(),
                content: Some("第一句正常消息".into()),
                reasoning_content: None,
                tool_calls: None,
                tool_call_id: None,
                name: None,
                usage: None,
            })
            .unwrap();

        // Negative: inject raw invalid UTF-8 torn bytes into log.jsonl AND corrupt state.json
        let mut f = OpenOptions::new()
            .append(true)
            .open(store.log_path())
            .unwrap();
        f.write_all(b"\xff\xfe{\"seq\":99,\"role\":\"user\"\n").unwrap();
        drop(f);

        store
            .append(SessionEntry {
                seq: 0,
                ts: String::new(),
                role: "assistant".into(),
                content: Some("第二句正常回复".into()),
                reasoning_content: None,
                tool_calls: None,
                tool_call_id: None,
                name: None,
                usage: None,
            })
            .unwrap();

        fs::write(store.dir().join("state.json"), b"\xff\xfe{not-utf8").unwrap();

        // Positive: reopening must degrade cleanly (never Err) and read_all/assemble_messages recover both valid turns
        let reopened = SessionStore::open(&dir, "system", "phone").expect("corrupt state must not brick open");
        let all = reopened.read_all().expect("corrupt UTF-8 line must not brick read_all");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].content.as_deref(), Some("第一句正常消息"));
        assert_eq!(all[1].content.as_deref(), Some("第二句正常回复"));

        let msgs = reopened.assemble_messages("sys").expect("assemble succeeds");
        assert_eq!(msgs.len(), 3); // system + user + assistant

        let _ = fs::remove_dir_all(&dir);
    }
}
