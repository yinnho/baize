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
            "Write or update a customizable UI, voice, or desktop app file under /home/ui/ (theme.toml, layout.toml, actions.toml, voice.toml, voice-hotwords.txt, widgets/*.toml, home/index.html, apps/<id>/index.html, or apps/<id>/app.json for native ARM64-musl TUI apps) and trigger instant hot-reload.",
            json!({
                "type": "object",
                "properties": {
                    "rel_path": { "type": "string", "description": "Relative path under /home/ui/, e.g. layout.toml, theme.toml, actions.toml, voice.toml, voice-hotwords.txt, widgets/brief.toml, home/index.html, apps/sudoku/index.html, or apps/claude/app.json" },
                    "content": { "type": "string", "description": "Valid TOML (for .toml), JSON (for app.json/.open_app), plain text (for .txt), or self-contained HTML/CSS/JS (for .html/.css/.js)" }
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
            if let Some(prov) = val.get("asr_provider") {
                let p = prov
                    .as_str()
                    .map(str::trim)
                    .ok_or_else(|| anyhow!("voice.toml asr_provider must be a string"))?;
                const VALID_ASR: &[&str] =
                    &["auto", "siliconflow", "groq", "openai", "custom", "local"];
                if !VALID_ASR.contains(&p) {
                    bail!(
                        "voice.toml asr_provider must be one of {:?}, got '{p}'",
                        VALID_ASR
                    );
                }
            }
            // Secret hygiene: never allow API keys to be stored inside /home/ui/voice.toml
            if val.get("api_key").is_some() || val.get("asr_api_key").is_some() {
                bail!("voice.toml must not store secrets/api_key; configure SILICONFLOW_API_KEY or GROQ_API_KEY in /etc/aginx/env");
            }
        }
    } else if rel == ".open_app" {
        let v: Value = serde_json::from_str(content)
            .map_err(|e| anyhow!("invalid JSON for /home/ui/.open_app: {e}"))?;
        let is_close = v.get("close").and_then(|b| b.as_bool()) == Some(true);
        let app_id = v.get("app").and_then(|s| s.as_str()).unwrap_or("").trim();
        if !is_close && (app_id.is_empty() || app_id.contains("..") || app_id.contains('/')) {
            bail!("invalid .open_app payload: require {{\"close\":true}} or valid {{\"app\":\"<id>\"}}");
        }
        if !is_close {
            let app_dir = ws.home_dir.join("ui/apps").join(app_id);
            let web_entry = app_dir.join("index.html");
            let tui_meta = app_dir.join("app.json");
            let is_tui = std::fs::read_to_string(&tui_meta)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|m| m.get("kind").and_then(|k| k.as_str()).map(|k| k == "tui"))
                .unwrap_or(false);
            if !web_entry.is_file() && !is_tui {
                bail!("app '{app_id}' not found at {}", app_dir.display());
            }
        }
        let ui_root = ws.home_dir.join("ui");
        std::fs::create_dir_all(&ui_root)?;
        let tmp = ui_root.join(".open_app.tmp");
        let dst = ui_root.join(".open_app");
        std::fs::write(&tmp, content)?;
        std::fs::rename(&tmp, &dst)?;
        return Ok(ToolOutput {
            content: if is_close {
                "signaled Phone Shell to close active app and return Home".into()
            } else {
                format!("signaled Phone Shell to open app '{app_id}' on screen")
            },
            ui_reload: true,
        });
    } else if let Some(app_id) = parse_app_manifest_id(rel) {
        let v: Value = serde_json::from_str(content)
            .map_err(|e| anyhow!("invalid JSON for /home/ui/{rel}: {e}"))?;
        let obj = v
            .as_object()
            .ok_or_else(|| anyhow!("app.json must be a JSON object"))?;
        let name = obj
            .get("name")
            .and_then(|s| s.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("app.json requires non-empty 'name'"))?;
        let kind = obj
            .get("kind")
            .and_then(|s| s.as_str())
            .unwrap_or("web");
        if kind != "tui" && kind != "web" {
            bail!("app.json 'kind' must be 'tui' or 'web', got '{kind}'");
        }
        if kind == "tui" {
            let exec = obj
                .get("exec")
                .and_then(|e| e.as_array())
                .ok_or_else(|| anyhow!("TUI app.json requires non-empty 'exec' string array"))?;
            if exec.is_empty() {
                bail!("TUI app.json 'exec' array cannot be empty");
            }
            for (i, arg) in exec.iter().enumerate() {
                let s = arg
                    .as_str()
                    .map(str::trim)
                    .ok_or_else(|| anyhow!("TUI app.json exec[{i}] must be a string"))?;
                if s.is_empty() || s.contains('\0') {
                    bail!("TUI app.json exec[{i}] must be a non-empty string");
                }
            }
            if let Some(mb) = obj.get("managed_bin").and_then(|b| b.as_str()) {
                let apps_bin = ws.home_dir.join("apps/bin");
                let mb_path = Path::new(mb);
                if !mb_path.is_absolute()
                    || mb.contains("..")
                    || mb_path.parent() != Some(apps_bin.as_path())
                {
                    bail!(
                        "app.json 'managed_bin' must be a direct file inside {} (never /var/bin)",
                        apps_bin.display()
                    );
                }
            }
        }

        let ui_root = ws.home_dir.join("ui");
        let target = ui_root.join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&target, content)?;
        let sig = json!({
            "refresh_apps": true,
            "toast": format!("已添加应用「{name}」到桌面"),
        })
        .to_string();
        let tmp = ui_root.join(".open_app.tmp");
        let dst = ui_root.join(".open_app");
        if std::fs::write(&tmp, sig.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &dst);
        }
        return Ok(ToolOutput {
            content: format!(
                "registered {} app '{}' at {} (desktop refreshed)",
                kind,
                app_id,
                target.display()
            ),
            ui_reload: true,
        });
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
    let prev_backup = std::fs::read(&target).ok();
    std::fs::write(&target, content)?;

    // Self-verification gate (`diting ui-check --sandbox`) for HTML mini-apps / custom homes.
    // On failure or panic, roll back the broken file and return exact diagnostics so the agent
    // fixes the bug instead of telling the user a broken page is live on screen.
    if rel.ends_with(".html") {
        let app_root = target.parent().unwrap_or(&ui_root);
        if let Err(reason) = run_diting_ui_check(&target, app_root) {
            if let Some(old) = prev_backup {
                let _ = std::fs::write(&target, old);
            } else {
                let _ = std::fs::remove_file(&target);
            }
            bail!("diting ui-check FAILED for /home/ui/{rel} (rolled back): {reason}");
        }

        // Auto-launch newly written mini-app `/home/ui/apps/<id>/index.html` onto the phone screen!
        if let Some(app_id) = parse_mini_app_id(rel) {
            let title = extract_html_title_str(content).unwrap_or_else(|| app_id.to_string());
            let sig = json!({ "app": app_id, "title": title }).to_string();
            let tmp = ui_root.join(".open_app.tmp");
            let dst = ui_root.join(".open_app");
            if std::fs::write(&tmp, sig.as_bytes()).is_ok() {
                let _ = std::fs::rename(&tmp, &dst);
            }
            return Ok(ToolOutput {
                content: format!(
                    "updated {} (diting ui-check PASS; auto-launched app '{}' on screen)",
                    target.display(),
                    app_id
                ),
                ui_reload: true,
            });
        }
    }

    Ok(ToolOutput {
        content: format!("updated {} (ui_reload signaled)", target.display()),
        ui_reload: true,
    })
}

fn parse_mini_app_id(rel: &str) -> Option<&str> {
    let rest = rel.strip_prefix("apps/")?;
    let id = rest.strip_suffix("/index.html")?;
    if !id.is_empty() && !id.contains('/') && !id.contains("..") {
        Some(id)
    } else {
        None
    }
}

fn parse_app_manifest_id(rel: &str) -> Option<&str> {
    let rest = rel.strip_prefix("apps/")?;
    let id = rest.strip_suffix("/app.json")?;
    if !id.is_empty()
        && id.len() <= 48
        && !id.starts_with('.')
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Some(id)
    } else {
        None
    }
}

fn extract_html_title_str(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title>")? + 7;
    let end = lower[start..].find("</title>")? + start;
    let raw = html.get(start..end)?.trim();
    let clean = raw.split(['·', '|', '-', '—']).next().unwrap_or(raw).trim();
    if clean.is_empty() {
        None
    } else {
        Some(clean.chars().take(12).collect())
    }
}

fn run_diting_ui_check(target: &Path, app_root: &Path) -> Result<()> {
    let bin = std::env::var("DITING_BIN").unwrap_or_else(|_| "/var/bin/diting".to_string());
    if !Path::new(&bin).is_file() {
        return Ok(());
    }
    let mut child = std::process::Command::new(&bin)
        .args([
            "ui-check",
            &target.to_string_lossy(),
            "--width",
            "1080",
            "--height",
            "2252",
            "--sandbox",
            "--app-root",
            &app_root.to_string_lossy(),
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| anyhow!("failed to spawn {bin} ui-check: {e}"))?;

    let deadline = std::time::Instant::now() + Duration::from_secs(12);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    bail!("ui-check timed out after 12s");
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => bail!("ui-check wait error: {e}"),
        }
    }
    let out = child.wait_with_output()?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() {
        let detail = if !stdout.is_empty() {
            stdout
        } else if !stderr.is_empty() {
            stderr
        } else {
            format!("exit code {:?}", out.status.code())
        };
        bail!("{}", truncate_utf8_head_tail(&detail, 1200));
    }
    if let Ok(v) = serde_json::from_str::<Value>(&stdout) {
        if v.get("ok").and_then(|b| b.as_bool()) == Some(false) {
            bail!("{}", truncate_utf8_head_tail(&stdout, 1200));
        }
    }
    Ok(())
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

        // Negative 4: storing api_key in voice.toml MUST be rejected (secrets live in /etc/aginx/env)
        let bad_secret = execute_ui_write(
            &ws,
            &json!({
                "rel_path": "voice.toml",
                "content": "mode = \"wake\"\nasr_provider = \"siliconflow\"\nasr_api_key = \"sk-leak\"\n"
            }),
        );
        assert!(bad_secret.is_err(), "api_key in voice.toml must be rejected");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ui_write_html_auto_launches_on_pass_and_rolls_back_on_uicheck_fail() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("baize-ui-html-gate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ui")).unwrap();
        let ws = Workspace::load(&dir, "system");

        // Stub `diting` script that succeeds unless the HTML contains "BROKEN_TRIGGER"
        let fake_diting = dir.join("fake-diting.sh");
        std::fs::write(
            &fake_diting,
            "#!/bin/sh\nFILE=\"$2\"\nif grep -q BROKEN_TRIGGER \"$FILE\"; then\n  echo '{\"ok\":false,\"js_errors\":[\"boom\"]}'\n  exit 1\nfi\necho '{\"ok\":true,\"render_ms\":12,\"js_errors\":[]}'\nexit 0\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake_diting, std::fs::Permissions::from_mode(0o755)).unwrap();
        // SAFETY: isolated test env var read only by `run_diting_ui_check`.
        unsafe { std::env::set_var("DITING_BIN", &fake_diting) };

        // Positive: valid mini-app passes ui-check and writes `.open_app` auto-launch signal
        let ok = execute_ui_write(
            &ws,
            &json!({
                "rel_path": "apps/game2048/index.html",
                "content": "<!doctype html><html><head><title>2048 · baize</title></head><body>ok</body></html>"
            }),
        )
        .expect("valid mini-app passes ui-check");
        assert!(ok.content.contains("auto-launched"));
        let sig = std::fs::read_to_string(dir.join("ui/.open_app")).unwrap();
        assert!(sig.contains("\"game2048\"") && sig.contains("\"2048\""));

        // Negative: broken HTML fails ui-check and rolls back to previous working file!
        let bad = execute_ui_write(
            &ws,
            &json!({
                "rel_path": "apps/game2048/index.html",
                "content": "<html><body>BROKEN_TRIGGER</body></html>"
            }),
        );
        assert!(bad.is_err(), "failing ui-check must return error");
        let preserved = std::fs::read_to_string(dir.join("ui/apps/game2048/index.html")).unwrap();
        assert!(preserved.contains("2048 · baize"), "previous good HTML must be rolled back");

        unsafe { std::env::remove_var("DITING_BIN") };
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ui_write_validates_tui_app_json_positive_and_negative() {
        let dir = std::env::temp_dir().join(format!("baize-ui-tui-manifest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ui")).unwrap();
        let ws = Workspace::load(&dir, "system");

        // Positive 1: valid TUI app manifest registers icon + refreshes desktop
        let managed = dir.join("apps/bin/mycli");
        let ok = execute_ui_write(
            &ws,
            &json!({
                "rel_path": "apps/claude/app.json",
                "content": json!({
                    "name": "Claude Code",
                    "kind": "tui",
                    "exec": ["/var/bin/claude"],
                    "cwd": "/home",
                    "icon": "claude",
                    "managed_bin": managed.to_string_lossy(),
                }).to_string()
            }),
        )
        .expect("valid tui app.json accepted");
        assert!(ok.ui_reload);
        assert!(dir.join("ui/apps/claude/app.json").is_file());
        let sig = std::fs::read_to_string(dir.join("ui/.open_app")).unwrap();
        assert!(sig.contains("refresh_apps") && sig.contains("Claude Code"));

        // Positive 2: `.open_app` targeting a registered TUI app passes validation
        let launch = execute_ui_write(
            &ws,
            &json!({
                "rel_path": ".open_app",
                "content": r#"{"app":"claude"}"#
            }),
        )
        .expect("opening registered TUI app allowed");
        assert!(launch.ui_reload);

        // Negative 1: empty exec rejected
        let bad_exec = execute_ui_write(
            &ws,
            &json!({
                "rel_path": "apps/bad/app.json",
                "content": r#"{"name":"Bad","kind":"tui","exec":[]}"#
            }),
        );
        assert!(bad_exec.is_err(), "empty exec must be rejected");

        // Negative 2: managed_bin pointing outside <home>/apps/bin/ (e.g. /var/bin) rejected
        let bad_bin = execute_ui_write(
            &ws,
            &json!({
                "rel_path": "apps/evil/app.json",
                "content": r#"{"name":"Evil","kind":"tui","exec":["/var/bin/claude"],"managed_bin":"/var/bin/aginx-term"}"#
            }),
        );
        assert!(bad_bin.is_err(), "managed_bin outside <home>/apps/bin/ must be rejected");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
