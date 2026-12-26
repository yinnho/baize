//! Native tool registry and sandbox boundaries (zero MCP).
//!
//! Direct-links `aginx-file` and `aginx-mem` in-process, provides a sanitized
//! `bash` tool, and a schema-validated `ui_write` tool for `/home/ui/`
//! (enabling Agent-generated customizable interfaces with Safe Shell fallback).

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use tokio::process::Command;

use crate::api_leg::{api_tool_definitions, try_execute_api_tool};
use crate::experience::{ExperienceOutcome, ExperienceStore};
use crate::research::ResearchEngine;
use crate::workspace::Workspace;

const BASH_TIMEOUT_SECS: u64 = 120;
const BASH_OUTPUT_CAP_BYTES: usize = 6 * 1024;

const STRIPPED_ENV_VARS: &[&str] = &[
    "AGINXBRAIN_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GROK_API_KEY",
    "AGINX_RELAY_SECRET",
    "AGINX_JWT_SECRET",
    "AGINX_SECRET_TOKEN",
];

#[derive(Debug, Clone)]
pub struct ToolOutput {
    pub content: String,
    /// Signals Phone/Terminal Shell to validate and hot-reload `/home/ui/`.
    pub ui_reload: bool,
}

/// Return OpenAI `tools` JSON Schema definitions enabled for this workspace.
pub fn tool_definitions(ws: &Workspace) -> Vec<Value> {
    let mut defs = vec![
        fn_schema(
            "file_read",
            "Read a text or document file within the allowed workspace.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path relative to workspace or absolute inside /home or /tmp" }
                },
                "required": ["path"]
            }),
        ),
        fn_schema(
            "file_write",
            "Write UTF-8 text content to a file within the allowed workspace.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
        ),
        fn_schema(
            "file_list",
            "List files and subdirectories in a directory within the allowed workspace.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Directory path (defaults to workspace root)" }
                }
            }),
        ),
        fn_schema(
            "knowledge_list",
            "List canonical knowledge files under /home/knowledge/.",
            json!({ "type": "object", "properties": {} }),
        ),
        fn_schema(
            "knowledge_read",
            "Read a canonical knowledge entry by name.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" }
                },
                "required": ["name"]
            }),
        ),
        fn_schema(
            "knowledge_rulings",
            "List all ruling knowledge entries (owner decisions).",
            json!({ "type": "object", "properties": {} }),
        ),
        fn_schema(
            "ui_write",
            "Write or update a customizable UI or voice file under /home/ui/ (theme.toml, layout.toml, actions.toml, voice.toml, voice-hotwords.txt, widgets/*.toml, home/index.html, or apps/<id>/index.html) and trigger instant hot-reload.",
            json!({
                "type": "object",
                "properties": {
                    "rel_path": { "type": "string", "description": "Relative path under /home/ui/, e.g. layout.toml, theme.toml, actions.toml, voice.toml, voice-hotwords.txt, widgets/brief.toml, home/index.html, or apps/sudoku/index.html" },
                    "content": { "type": "string", "description": "Valid TOML (for .toml), plain text (for .txt), or self-contained HTML/CSS/JS (for .html/.css/.js)" }
                },
                "required": ["rel_path", "content"]
            }),
        ),
        fn_schema(
            "experience_record",
            "Record a reusable positive winning strategy or negative pitfall into /home/experience/.",
            json!({
                "type": "object",
                "properties": {
                    "domain": { "type": "string", "description": "Domain or agent id (e.g. system, global, weixin-oa, ui)" },
                    "outcome": { "type": "string", "enum": ["positive", "negative"] },
                    "task": { "type": "string", "description": "Short task summary" },
                    "lesson": { "type": "string", "description": "What worked or failed and why" },
                    "action": { "type": "string", "description": "Recommended rule for future tasks" }
                },
                "required": ["domain", "outcome", "task", "lesson"]
            }),
        ),
        fn_schema(
            "experience_search",
            "Search past positive and negative experiences in /home/experience/ before handling complex tasks.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Space-separated keywords to match" },
                    "domain": { "type": "string", "description": "Optional domain filter" }
                },
                "required": ["query"]
            }),
        ),
        fn_schema(
            "research_search",
            "Search accumulated autonomous research notes under /home/research/ by keywords or topic.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Keywords to search across research notes" },
                    "topic": { "type": "string", "description": "Optional topic directory filter" }
                },
                "required": ["query"]
            }),
        ),
    ];

    if ws.allow_bash() {
        defs.push(fn_schema(
            "bash",
            "Execute a local shell command (/bin/sh -c) with sanitized environment.",
            json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" }
                },
                "required": ["command"]
            }),
        ));
    }

    // Append all allowed, non-admin D17 api-leg tools dynamically from /home/channels/*/leg/api-leg.toml
    defs.extend(api_tool_definitions(ws));

    defs
}

fn fn_schema(name: &str, description: &str, parameters: Value) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": name,
            "description": description,
            "parameters": parameters,
        }
    })
}

/// Normalize and validate a file path against the workspace sandbox.
///
/// Hard rules (NATIVE-AGENT.md §3):
/// - Never allow access to `/etc/aginx` (platform root) or `/var/lib/aginx/secret`.
/// - `system` agent is restricted to `ws.home_dir` and `/tmp` (or system temp dir).
/// - Sub-workflows are restricted to `ws.workspace_root` and `/tmp`.
pub fn resolve_sandboxed_path(ws: &Workspace, raw: &str) -> Result<PathBuf> {
    let candidate = if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        ws.workspace_root.join(raw)
    };

    let normalized = canonicalize_allowing_missing_leaf(&candidate)?;

    // Hard forbidden platform/secret roots
    for forbidden in ["/etc/aginx", "/private/etc/aginx", "/var/lib/aginx/secret"] {
        if normalized.starts_with(forbidden) {
            bail!("PermissionDenied: access to protected path {} is forbidden", normalized.display());
        }
    }

    let allowed_root = if ws.agent_id == "system" {
        canonicalize_allowing_missing_leaf(&ws.home_dir)?
    } else {
        canonicalize_allowing_missing_leaf(&ws.workspace_root)?
    };
    let tmp_root = canonicalize_allowing_missing_leaf(&std::env::temp_dir())?;
    let unix_tmp = canonicalize_allowing_missing_leaf(Path::new("/tmp"))
        .unwrap_or_else(|_| PathBuf::from("/tmp"));

    if normalized.starts_with(&allowed_root)
        || normalized.starts_with(&tmp_root)
        || normalized.starts_with(&unix_tmp)
    {
        Ok(normalized)
    } else {
        bail!(
            "PermissionDenied: path {} escapes allowed sandbox {}",
            normalized.display(),
            allowed_root.display()
        )
    }
}

fn canonicalize_allowing_missing_leaf(path: &Path) -> Result<PathBuf> {
    if let Ok(c) = std::fs::canonicalize(path) {
        return Ok(c);
    }
    // Walk up until an existing ancestor is found, canonicalize it, then rejoin normalized tail.
    let mut existing = path.to_path_buf();
    let mut tail = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        if !existing.pop() {
            break;
        }
    }
    let mut base = if existing.exists() {
        std::fs::canonicalize(&existing)?
    } else {
        existing
    };
    for part in tail.into_iter().rev() {
        base.push(part);
    }
    // Clean any remaining lexical `..`
    let mut out = PathBuf::new();
    for comp in base.components() {
        match comp {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    Ok(out)
}

/// Dispatch a tool call by name.
pub async fn execute_tool(ws: &Workspace, name: &str, args: &Value) -> Result<ToolOutput> {
    match name {
        "file_read" | "file_write" | "file_list" => {
            let raw_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or(".");
            let resolved = resolve_sandboxed_path(ws, raw_path)?;
            let mut input = args.clone();
            if let Some(obj) = input.as_object_mut() {
                obj.insert(
                    "_ctx".to_string(),
                    json!({
                        "home_dir": ws.home_dir.to_string_lossy(),
                        "agent_name": ws.agent_id,
                        "resolved": { "path": resolved.to_string_lossy() }
                    }),
                );
            }
            let res = aginx_file::execute_tool(name, &input)
                .await
                .ok_or_else(|| anyhow!("aginx-file rejected unknown tool {name}"))?;
            let content = res.map_err(|e| anyhow!("{e}"))?;
            let ui_dir = canonicalize_allowing_missing_leaf(&ws.home_dir.join("ui"))
                .unwrap_or_else(|_| ws.home_dir.join("ui"));
            let ui_reload = name == "file_write" && resolved.starts_with(&ui_dir);
            Ok(ToolOutput { content, ui_reload })
        }
        "knowledge_list" | "knowledge_read" | "knowledge_rulings" => {
            let mut input = args.clone();
            if let Some(obj) = input.as_object_mut() {
                obj.insert(
                    "_ctx".to_string(),
                    json!({
                        "agent_id": ws.agent_id,
                        "home_dir": ws.home_dir.to_string_lossy(),
                        "workspace_root": ws.home_dir.to_string_lossy(),
                    }),
                );
            }
            let fallback = aginx_mem::AgmemCtx {
                agent_id: ws.agent_id.clone(),
                owner_id: Some("default".to_string()),
                user_id: Some("local".to_string()),
                home_dir: Some(ws.home_dir.clone()),
                db_path: None,
                workspace_root: Some(ws.home_dir.clone()),
            };
            let res = aginx_mem::execute_tool(name, &input, None, Some(&ws.home_dir), fallback)
                .await
                .ok_or_else(|| anyhow!("aginx-mem rejected unknown tool {name}"))?;
            let content = res.map_err(|e| anyhow!("{e}"))?;
            Ok(ToolOutput {
                content,
                ui_reload: false,
            })
        }
        "ui_write" => execute_ui_write(ws, args),
        "experience_record" => {
            let domain = args
                .get("domain")
                .and_then(|v| v.as_str())
                .unwrap_or(&ws.agent_id);
            let outcome_raw = args
                .get("outcome")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'outcome'"))?;
            let outcome = ExperienceOutcome::parse(outcome_raw)?;
            let task = args.get("task").and_then(|v| v.as_str()).unwrap_or("");
            let lesson = args
                .get("lesson")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'lesson'"))?;
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
            let entry = ExperienceStore::record(
                &ws.home_dir,
                domain,
                outcome,
                task,
                lesson,
                action,
                "agent",
            )?;
            Ok(ToolOutput {
                content: format!(
                    "recorded {} experience {} in domain '{}'",
                    entry.outcome.symbol(),
                    entry.id,
                    entry.domain
                ),
                ui_reload: false,
            })
        }
        "experience_search" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let domain = args.get("domain").and_then(|v| v.as_str());
            let hits = ExperienceStore::search(&ws.home_dir, query, domain, 8);
            Ok(ToolOutput {
                content: serde_json::to_string_pretty(&hits)?,
                ui_reload: false,
            })
        }
        "research_search" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let topic = args.get("topic").and_then(|v| v.as_str());
            let hits = ResearchEngine::search_notes(&ws.home_dir, query, topic, 8);
            Ok(ToolOutput {
                content: serde_json::to_string_pretty(&hits)?,
                ui_reload: false,
            })
        }
        "bash" => {
            if !ws.allow_bash() {
                bail!("PermissionDenied: bash is disabled for agent '{}'", ws.agent_id);
            }
            let cmd = args
                .get("command")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'command' parameter"))?;
            let content = execute_bash(ws, cmd).await?;
            Ok(ToolOutput {
                content,
                ui_reload: false,
            })
        }
        other => {
            if let Some(content) = try_execute_api_tool(ws, other, args).await? {
                return Ok(ToolOutput {
                    content,
                    ui_reload: false,
                });
            }
            bail!("unknown or disallowed tool: {other}")
        }
    }
}

fn execute_ui_write(ws: &Workspace, args: &Value) -> Result<ToolOutput> {
    let rel = args
        .get("rel_path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing 'rel_path'"))?;
    let content = args
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing 'content'"))?;

    if Path::new(rel).is_absolute() || rel.contains("..") {
        bail!("PermissionDenied: ui_write rel_path must stay inside /home/ui/");
    }
    if rel.ends_with(".toml") {
        // Schema/syntax gate before touching disk so malformed TOML never breaks UI.
        let val: toml::Value = toml::from_str(content)
            .map_err(|e| anyhow!("invalid TOML for /home/ui/{rel}: {e}"))?;
        if rel == "layout.toml" {
            const VALID_BLOCKS: &[&str] = &[
                "status_bar", "clock_hero", "beast_orb", "metric_row",
                "chat_feed", "widgets", "quote", "action_grid", "voice_bar", "spacer",
            ];
            let blocks = val
                .get("block")
                .and_then(|b| b.as_array())
                .ok_or_else(|| anyhow!("layout.toml must declare non-empty [[block]] entries"))?;
            if blocks.is_empty() {
                bail!("layout.toml [[block]] list cannot be empty");
            }
            for (i, b) in blocks.iter().enumerate() {
                let kind = b.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if !VALID_BLOCKS.contains(&kind) {
                    bail!(
                        "layout.toml block[{i}] unknown type '{kind}'; valid: {}",
                        VALID_BLOCKS.join(", ")
                    );
                }
            }
        } else if rel == "voice.toml" {
            if let Some(mode) = val.get("mode").and_then(|v| v.as_str()) {
                if mode != "wake" && mode != "ptt" {
                    bail!("voice.toml mode must be 'wake' or 'ptt', got '{mode}'");
                }
            } else if val.get("mode").is_some() {
                bail!("voice.toml mode must be a string ('wake' or 'ptt')");
            }
            if let Some(ww) = val.get("wake_words") {
                let arr = ww
                    .as_array()
                    .ok_or_else(|| anyhow!("voice.toml wake_words must be a string array"))?;
                if arr.is_empty() {
                    bail!("voice.toml wake_words cannot be empty");
                }
                for (i, item) in arr.iter().enumerate() {
                    let s = item
                        .as_str()
                        .map(str::trim)
                        .ok_or_else(|| anyhow!("voice.toml wake_words[{i}] must be a string"))?;
                    if s.is_empty() || s.chars().count() > 16 {
                        bail!("voice.toml wake_words[{i}] must be 1..=16 characters");
                    }
                }
            }
            if let Some(sec) = val.get("awake_window_secs") {
                let n = sec
                    .as_integer()
                    .ok_or_else(|| anyhow!("voice.toml awake_window_secs must be an integer"))?;
                if !(3..=60).contains(&n) {
                    bail!("voice.toml awake_window_secs must be in 3..=60, got {n}");
                }
            }
        }
    } else if rel.ends_with(".html") {
        if content.trim().is_empty() {
            bail!("invalid HTML for /home/ui/{rel}: content cannot be empty");
        }
    }

    let ui_root = ws.home_dir.join("ui");
    let target = ui_root.join(rel);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&target, content)?;
    Ok(ToolOutput {
        content: format!("updated {} (ui_reload signaled)", target.display()),
        ui_reload: true,
    })
}

async fn execute_bash(ws: &Workspace, command: &str) -> Result<String> {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c").arg(command).current_dir(&ws.workspace_root);
    for var in STRIPPED_ENV_VARS {
        cmd.env_remove(var);
    }

    let output = tokio::time::timeout(Duration::from_secs(BASH_TIMEOUT_SECS), cmd.output())
        .await
        .map_err(|_| anyhow!("bash command timed out after {BASH_TIMEOUT_SECS}s"))??;

    let mut combined = String::new();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stdout.is_empty() {
        combined.push_str(&stdout);
    }
    if !stderr.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str("[stderr]\n");
        combined.push_str(&stderr);
    }
    let truncated = truncate_utf8_head_tail(&combined, BASH_OUTPUT_CAP_BYTES);
    let code = output.status.code().unwrap_or(-1);
    Ok(format!("exit_code={code}\n{truncated}"))
}

/// Truncate UTF-8 text safely on `char_boundary`, preserving head and tail.
pub fn truncate_utf8_head_tail(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let half = max_bytes / 2;
    let mut head_end = half;
    while head_end > 0 && !text.is_char_boundary(head_end) {
        head_end -= 1;
    }
    let mut tail_start = text.len().saturating_sub(half);
    while tail_start < text.len() && !text.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    format!(
        "{}\n...[truncated {} bytes]...\n{}",
        &text[..head_end],
        text.len() - head_end - (text.len() - tail_start),
        &text[tail_start..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_write_validates_voice_toml_positive_and_negative() {
        let dir = std::env::temp_dir().join(format!("baize-ui-voice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ui")).unwrap();
        let ws = Workspace::load(&dir, "system");

        // Positive: valid customizable wake-word config writes & triggers reload
        let ok = execute_ui_write(
            &ws,
            &json!({
                "rel_path": "voice.toml",
                "content": "mode = \"wake\"\nwake_words = [\"小星\"]\nwake_aliases = [\"小新\", \"晓星\"]\nawake_window_secs = 12\nauto_speak = true\n"
            }),
        )
        .expect("valid voice.toml accepted");
        assert!(ok.ui_reload);
        assert!(dir.join("ui/voice.toml").exists());

        // Negative 1: bogus mode rejected
        let bad_mode = execute_ui_write(
            &ws,
            &json!({
                "rel_path": "voice.toml",
                "content": "mode = \"always_scream\"\nwake_words = [\"白泽\"]\n"
            }),
        );
        assert!(bad_mode.is_err(), "invalid voice mode must be rejected");

        // Negative 2: empty wake_words rejected
        let bad_words = execute_ui_write(
            &ws,
            &json!({
                "rel_path": "voice.toml",
                "content": "mode = \"wake\"\nwake_words = []\n"
            }),
        );
        assert!(bad_words.is_err(), "empty wake_words must be rejected");

        // Negative 3: out-of-range awake_window_secs rejected
        let bad_win = execute_ui_write(
            &ws,
            &json!({
                "rel_path": "voice.toml",
                "content": "mode = \"wake\"\nwake_words = [\"白泽\"]\nawake_window_secs = 999\n"
            }),
        );
        assert!(bad_win.is_err(), "awake_window_secs > 60 must be rejected");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
