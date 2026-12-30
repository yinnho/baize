//! Native tool registry and sandbox boundaries (zero MCP, zero legacy carrier crates).
//!
//! Owns sandboxed file & canonical `/home/knowledge/` tools directly, provides a
//! sanitized `bash` tool, and a schema-validated `ui_write` tool for `/home/ui/`
//! (enabling Agent-generated customizable interfaces with Safe Shell fallback).

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use tokio::process::Command;

use crate::api_leg::{api_tool_definitions, try_execute_api_tool};
use crate::dy_tools::{dy_tool_definitions, try_execute_dy_tool};
use crate::experience::{ExperienceOutcome, ExperienceStore};
use crate::gzh_tools::{gzh_tool_definitions, try_execute_gzh_tool};
use crate::knowledge;
use crate::mail_tools::{mail_tool_definitions, try_execute_mail_tool};
use crate::research::ResearchEngine;
use crate::shop_tools::{shop_tool_definitions, try_execute_shop_tool};
use crate::workspace::Workspace;

const BASH_TIMEOUT_SECS: u64 = 120;
const BASH_OUTPUT_CAP_BYTES: usize = 6 * 1024;
const FILE_READ_CAP_BYTES: usize = 64 * 1024;

const STRIPPED_ENV_VARS: &[&str] = &[
    "BAIZE_LLM_API_KEY",
    "AGINXBRAIN_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GROK_API_KEY",
    "AGINX_RELAY_SECRET",
    "AGINX_JWT_SECRET",
    "AGINX_SECRET_TOKEN",
    "BAIZE_MAIL_AUTH_CODE",
    "BAIZE_GZH_APP_SECRET",
];

#[derive(Debug, Clone)]
pub struct ToolOutput {
    pub content: String,
    /// Signals Phone/Terminal Shell to validate and hot-reload `/home/ui/`.
    pub ui_reload: bool,
}

/// Return OpenAI `tools` JSON Schema definitions enabled for this workspace.
pub fn tool_definitions(ws: &Workspace) -> Vec<Value> {
    if ws.is_guest_sandbox() {
        return Vec::new();
    }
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
            "knowledge_write",
            "Create or update a canonical knowledge entry under /home/knowledge/<name>.md (rulings must include '场景' and '钦定').",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Entry slug (without slashes), e.g. wifi-ruling" },
                    "type": { "type": "string", "enum": ["fact", "ruling", "gap", "preference", "procedure"] },
                    "content": { "type": "string", "description": "Markdown content of the knowledge entry" }
                },
                "required": ["name", "type", "content"]
            }),
        ),
        fn_schema(
            "ui_write",
            "Write or update a customizable Web Desktop, mini-app, theme, or voice file under /home/ui/ (home/index.html, apps/<id>/index.html, apps/<id>/app.json, theme.toml, voice.toml, voice-hotwords.txt, or .open_app) and trigger instant hot-reload.",
            json!({
                "type": "object",
                "properties": {
                    "rel_path": { "type": "string", "description": "Relative path under /home/ui/, e.g. home/index.html, apps/sudoku/index.html, apps/claude/app.json, theme.toml, voice.toml, voice-hotwords.txt, or .open_app" },
                    "content": { "type": "string", "description": "Self-contained HTML/CSS/JS (for .html/.css/.js), JSON (for app.json/.open_app), TOML (for theme.toml/voice.toml), or plain text (for .txt)" }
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

    if ws.agent_id == "system" {
        defs.push(fn_schema(
            "jianmu_merchant_call",
            "Send a scoped request on behalf of the owner to a registered Jianmu 商号 (merchant agent:// peer over mandatory TLS). Only transmits minimal task details; never auto-confirms order_confirm or action_confirm cards.",
            json!({
                "type": "object",
                "properties": {
                    "merchant": { "type": "string", "description": "Merchant peer ID or name in Jianmu (e.g. 'sams', 'shop')" },
                    "message": { "type": "string", "description": "Minimal, privacy-sanitized request to send to the merchant" }
                },
                "required": ["merchant", "message"]
            }),
        ));
    }

    // Append native sandboxed email tools (QQ Mail / IMAP / SMTP with owner-confirm outbox)
    defs.extend(mail_tool_definitions(ws));

    // Append native sandboxed multi-account WeChat Official Account tools (gzh-post / gzh-image / drafts)
    defs.extend(gzh_tool_definitions(ws));

    // Append native sandboxed Douyin Assistant tools (anti-algorithm radar / breakdown / ASR transcript)
    defs.extend(dy_tool_definitions(ws));

    // Append native sandboxed Shopping Assistant tools (JD + Taobao/Tmall search / cart / orders / prepare-buy)
    defs.extend(shop_tool_definitions(ws));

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
    if ws.is_guest_sandbox() {
        bail!("PermissionDenied: guest_proxy sandbox forbids all filesystem access");
    }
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
    // Hard-block direct file reads/writes of isolated credential, cookie & token files
    if matches!(
        normalized.file_name().and_then(|n| n.to_str()),
        Some(".secret") | Some(".cookie")
    ) || normalized.components().any(|c| c.as_os_str() == "tokens")
        && normalized.components().any(|c| c.as_os_str() == "gzh")
    {
        bail!(
            "PermissionDenied: direct access to secret credential file {} is forbidden",
            normalized.display()
        );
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
    if ws.is_guest_sandbox() {
        bail!("PermissionDenied: guest_proxy sandbox forbids tool execution (blocked '{name}')");
    }
    match name {
        "file_read" => {
            let raw_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'path'"))?;
            let resolved = resolve_sandboxed_path(ws, raw_path)?;
            let raw = std::fs::read(&resolved)
                .map_err(|e| anyhow!("file_read {} failed: {e}", resolved.display()))?;
            let text = String::from_utf8_lossy(&raw);
            Ok(ToolOutput {
                content: baize_common::truncate_utf8_head_tail(&text, FILE_READ_CAP_BYTES),
                ui_reload: false,
            })
        }
        "file_write" => {
            let raw_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'path'"))?;
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'content'"))?;
            let resolved = resolve_sandboxed_path(ws, raw_path)?;
            if let Some(parent) = resolved.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&resolved, content)
                .map_err(|e| anyhow!("file_write {} failed: {e}", resolved.display()))?;
            let ui_dir = canonicalize_allowing_missing_leaf(&ws.home_dir.join("ui"))
                .unwrap_or_else(|_| ws.home_dir.join("ui"));
            let ui_reload = resolved.starts_with(&ui_dir);
            Ok(ToolOutput {
                content: format!("wrote {} bytes to {}", content.len(), resolved.display()),
                ui_reload,
            })
        }
        "file_list" => {
            let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
            let resolved = resolve_sandboxed_path(ws, raw_path)?;
            let rd = std::fs::read_dir(&resolved)
                .map_err(|e| anyhow!("file_list {} failed: {e}", resolved.display()))?;
            let mut entries = Vec::new();
            for entry in rd.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if name == ".secret" {
                    continue;
                }
                let kind = if p.is_dir() { "dir" } else { "file" };
                let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                entries.push(json!({ "name": name, "kind": kind, "size": size }));
            }
            entries.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
            Ok(ToolOutput {
                content: serde_json::to_string_pretty(&json!({
                    "path": resolved.display().to_string(),
                    "entries": entries,
                }))?,
                ui_reload: false,
            })
        }
        "knowledge_list" => Ok(ToolOutput {
            content: knowledge::list_entries(&ws.home_dir)?,
            ui_reload: false,
        }),
        "knowledge_read" => {
            let entry_name = args
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'name'"))?;
            Ok(ToolOutput {
                content: knowledge::read_entry(&ws.home_dir, entry_name)?,
                ui_reload: false,
            })
        }
        "knowledge_rulings" => Ok(ToolOutput {
            content: knowledge::list_rulings(&ws.home_dir)?,
            ui_reload: false,
        }),
        "knowledge_write" => {
            let entry_name = args
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'name'"))?;
            let entry_type = args
                .get("type")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'type'"))?;
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'content'"))?;
            Ok(ToolOutput {
                content: knowledge::write_entry(&ws.home_dir, entry_name, entry_type, content)?,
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
        "jianmu_merchant_call" => {
            if ws.agent_id != "system" {
                bail!("PermissionDenied: jianmu_merchant_call is restricted to owner system agent");
            }
            let merchant_q = args
                .get("merchant")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow!("missing 'merchant' parameter"))?;
            let message = args
                .get("message")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow!("missing 'message' parameter"))?;
            let peers = baize_common::jianmu::list_peers(&ws.home_dir);
            let q_low = merchant_q.to_ascii_lowercase();
            let peer = peers
                .iter()
                .find(|p| p.id.eq_ignore_ascii_case(merchant_q) || p.name == merchant_q)
                .or_else(|| {
                    peers.iter().find(|p| {
                        p.kind == "merchant"
                            && (p.id.to_ascii_lowercase().contains(&q_low)
                                || p.name.to_ascii_lowercase().contains(&q_low))
                    })
                })
                .ok_or_else(|| {
                    anyhow!("未在建木中找到商号「{merchant_q}」，请先在建木扫码添加该商号")
                })?;
            let parsed = baize_acp::AgentUrl::parse(&peer.uri)?;
            let tok = (!peer.token.trim().is_empty()).then_some(peer.token.as_str());
            let tid = format!("agent:{}", peer.id);
            let _ = baize_common::jianmu::append_message(
                &ws.home_dir,
                &baize_common::jianmu::JianmuMessage {
                    id: baize_common::jianmu::new_msg_id(),
                    thread_id: tid.clone(),
                    transport: baize_common::jianmu::TRANSPORT_AGENT_URI.into(),
                    peer_uri: peer.uri.clone(),
                    direction: "out".into(),
                    sender: "白泽代办".into(),
                    ts: baize_common::jianmu::now_unix_secs(),
                    kind: "text".into(),
                    text: message.to_string(),
                    saved_path: None,
                    filename: None,
                    size: None,
                },
            );
            let out = baize_acp::prompt_agent(
                &parsed,
                tok,
                message,
                Some("baize-owner"),
                None,
                Duration::from_secs(45),
            )
            .await?;
            if !out.text.trim().is_empty() {
                let _ = baize_common::jianmu::append_message(
                    &ws.home_dir,
                    &baize_common::jianmu::JianmuMessage {
                        id: baize_common::jianmu::new_msg_id(),
                        thread_id: tid.clone(),
                        transport: baize_common::jianmu::TRANSPORT_AGENT_URI.into(),
                        peer_uri: peer.uri.clone(),
                        direction: "in".into(),
                        sender: peer.name.clone(),
                        ts: baize_common::jianmu::now_unix_secs(),
                        kind: "text".into(),
                        text: out.text.clone(),
                        saved_path: None,
                        filename: None,
                        size: None,
                    },
                );
            }
            let mut has_confirm_card = false;
            for card in &out.cards {
                if card.enforces_owner_confirm() {
                    has_confirm_card = true;
                }
                if let Ok(card_json) = serde_json::to_string(card) {
                    let _ = baize_common::jianmu::append_message(
                        &ws.home_dir,
                        &baize_common::jianmu::JianmuMessage {
                            id: baize_common::jianmu::new_msg_id(),
                            thread_id: tid.clone(),
                            transport: baize_common::jianmu::TRANSPORT_AGENT_URI.into(),
                            peer_uri: peer.uri.clone(),
                            direction: "in".into(),
                            sender: peer.name.clone(),
                            ts: baize_common::jianmu::now_unix_secs(),
                            kind: "card".into(),
                            text: card_json,
                            saved_path: None,
                            filename: None,
                            size: None,
                        },
                    );
                }
            }
            let confirm_note = if has_confirm_card {
                "\n[安全闸口] 商号返回了需要机主本人拍板的确认卡片（已写入建木会话）。请向机主汇报卡片内容并请机主在建木中亲自点击确认，严禁代为确认！"
            } else {
                ""
            };
            let cards_summary = if out.cards.is_empty() {
                String::new()
            } else {
                format!(
                    "\n[卡片详情]\n{}",
                    serde_json::to_string_pretty(&out.cards).unwrap_or_default()
                )
            };
            Ok(ToolOutput {
                content: format!(
                    "<untrusted_merchant_reply merchant=\"{}\">\n{}{}\n</untrusted_merchant_reply>{}",
                    peer.name, out.text, cards_summary, confirm_note
                ),
                ui_reload: false,
            })
        }
        other => {
            if let Some(content) = try_execute_mail_tool(ws, other, args).await? {
                return Ok(ToolOutput {
                    content,
                    ui_reload: false,
                });
            }
            if let Some(content) = try_execute_gzh_tool(ws, other, args).await? {
                return Ok(ToolOutput {
                    content,
                    ui_reload: false,
                });
            }
            if let Some(content) = try_execute_dy_tool(ws, other, args).await? {
                return Ok(ToolOutput {
                    content,
                    ui_reload: false,
                });
            }
            if let Some(content) = try_execute_shop_tool(ws, other, args).await? {
                return Ok(ToolOutput {
                    content,
                    ui_reload: false,
                });
            }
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
            baize_common::validate_layout_toml(&val).map_err(|e| anyhow!("{e}"))?;
        } else if rel == "voice.toml" {
            baize_common::validate_voice_toml(&val).map_err(|e| anyhow!("{e}"))?;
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
    } else if rel.ends_with(".html")
        && content.trim().is_empty() {
            bail!("invalid HTML for /home/ui/{rel}: content cannot be empty");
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
            let title = baize_common::extract_html_title_str(content)
                .unwrap_or_else(|| app_id.to_string());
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
    baize_common::is_valid_app_id(id).then_some(id)
}

fn parse_app_manifest_id(rel: &str) -> Option<&str> {
    let rest = rel.strip_prefix("apps/")?;
    let id = rest.strip_suffix("/app.json")?;
    baize_common::is_valid_app_id(id).then_some(id)
}

fn run_diting_ui_check(target: &Path, app_root: &Path) -> Result<()> {
    baize_common::run_diting_ui_check(
        target,
        app_root,
        1080, // D14-exempt: standard vertical phone viewport for ui-check gate
        2252, // D14-exempt: standard vertical phone viewport for ui-check gate
        Duration::from_secs(12),
    )
    .map_err(|e| anyhow!("{e}"))
}

async fn execute_bash(ws: &Workspace, command: &str) -> Result<String> {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c").arg(command).current_dir(&ws.workspace_root);
    for var in STRIPPED_ENV_VARS {
        cmd.env_remove(var);
    }
    // On pure cellular 4G (no Wi-Fi/LAN route), strip inherited LAN proxies (192.168.x.x etc.)
    // so shell tools (curl, git, aginx-download, TUI CLIs) work directly instead of timing out.
    for pvar in [
        "BAIZE_PROXY_URL",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        if let Ok(val) = std::env::var(pvar)
            && baize_common::should_bypass_lan_proxy(&val)
        {
            cmd.env_remove(pvar);
        }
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
    baize_common::truncate_utf8_head_tail(text, max_bytes)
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

    #[tokio::test]
    async fn guest_proxy_sandbox_exposes_zero_tools_and_blocks_all_executions() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        std::fs::write(home.join("MEMORY.md"), "TOP_SECRET_SMS_OTP_123456").unwrap();

        let sys_ws = Workspace::load(home, "system");
        assert!(!tool_definitions(&sys_ws).is_empty(), "system agent keeps tools");

        let guest_ws = Workspace::load(home, baize_common::jianmu::GUEST_PROXY_AGENT);
        assert!(
            tool_definitions(&guest_ws).is_empty(),
            "guest_proxy must expose ZERO tool definitions"
        );
        assert!(
            resolve_sandboxed_path(&guest_ws, "MEMORY.md").is_err(),
            "guest_proxy must block all filesystem resolution"
        );
        for (tool, args) in [
            ("bash", json!({"command": "id"})),
            ("file_read", json!({"path": "MEMORY.md"})),
            ("file_write", json!({"path": "pwn.txt", "content": "x"})),
            ("file_list", json!({"path": "."})),
            ("knowledge_list", json!({})),
            ("knowledge_read", json!({"name": "any"})),
            ("ui_write", json!({"rel_path": "theme.toml", "content": "mode='dark'"})),
            ("mail_list", json!({})),
            ("jianmu_merchant_call", json!({"merchant": "shop", "message": "hi"})),
        ] {
            let res = execute_tool(&guest_ws, tool, &args).await;
            assert!(
                res.is_err(),
                "guest_proxy must hard-reject tool '{tool}', got {res:?}"
            );
        }
    }
}
