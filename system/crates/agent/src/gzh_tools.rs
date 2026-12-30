//! Native sandboxed WeChat Official Account (公众号助手) tools for `aginx-agent`,
//! delegating to `/var/bin/aginx-gzh`.
//!
//! Security & multi-account invariants:
//! 1. `aginx-agent` never touches `/home/gzh/accounts/*/.secret` or `/home/gzh/tokens/*.json` —
//!    credentials stay isolated inside the child `aginx-gzh` process with brain secrets stripped.
//! 2. `gzh_publish` ALWAYS passes `--from-agent`, enforcing per-account `publish_policy`:
//!    - `draft_only` (default): hard-refused; draft remains safely in WeChat draft box for human publish
//!    - `confirm`: queues a `PublishRequest` card in Phone「公众号助手」for 1-tap owner approval
//!    - `auto`: submits directly via `freepublish/submit` (48001 unverified wall explained cleanly)
//! 3. Supports unlimited Official Accounts selected by `nickname` or `appid`, preserving each
//!    account's dedicated `persona`, `author`, `theme_color`, and fixed-IP `proxy`.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use tokio::process::Command;

use crate::workspace::Workspace;

const GZH_TIMEOUT_SECS: u64 = 90;
const GZH_OUTPUT_CAP_BYTES: usize = 16 * 1024;

const STRIPPED_VARS: &[&str] = &[
    "BAIZE_LLM_API_KEY",
    "AGINXBRAIN_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GROK_API_KEY",
    "AGINX_RELAY_SECRET",
    "AGINX_JWT_SECRET",
    "AGINX_SECRET_TOKEN",
    "BAIZE_MAIL_AUTH_CODE",
];

fn gzh_tools_allowed(ws: &Workspace) -> bool {
    ws.agent_id == "system"
        || ws
            .policy
            .api_legs
            .iter()
            .any(|l| l == "weixin-oa" || l == "gzh")
        || ws.policy.api_tools.iter().any(|t| t.starts_with("gzh_"))
}

pub fn gzh_tool_definitions(ws: &Workspace) -> Vec<Value> {
    if !gzh_tools_allowed(ws) {
        return Vec::new();
    }
    vec![
        schema(
            "gzh_accounts",
            "List all bound WeChat Official Accounts (nickname, appid, persona/positioning, theme color, publish policy, proxy, pending publish requests). Never exposes AppSecret.",
            json!({ "type": "object", "properties": {} }),
        ),
        schema(
            "gzh_drafts",
            "List online drafts (or published articles) for a specific WeChat Official Account.",
            json!({
                "type": "object",
                "properties": {
                    "account": { "type": "string", "description": "Target Official Account nickname or appid (defaults to first bound account)" },
                    "kind": { "type": "string", "enum": ["drafts", "published", "materials"], "description": "What to list: drafts (default), published, or materials" },
                    "count": { "type": "integer", "description": "Number of items to fetch (1-20, default 12)" }
                }
            }),
        ),
        schema(
            "gzh_post",
            "Run the gzh-post flow: format Markdown into WeChat inline-styled HTML (using the target account's theme_color), upload cover & inline images (replacing [[IMG0]], [[IMG1]]...), and save to the Official Account's draft box.",
            json!({
                "type": "object",
                "properties": {
                    "account": { "type": "string", "description": "Target Official Account nickname or appid" },
                    "title": { "type": "string", "description": "Article title" },
                    "markdown": { "type": "string", "description": "Article body in Markdown (auto-formatted into WeChat inline-styled HTML; use [[IMG0]] placeholders for inline images)" },
                    "content_html": { "type": "string", "description": "Optional pre-styled WeChat HTML (overrides markdown if provided)" },
                    "author": { "type": "string", "description": "Optional author override (defaults to account author)" },
                    "digest": { "type": "string", "description": "Optional summary / digest" },
                    "cover_path": { "type": "string", "description": "Optional local cover image path (PNG/JPG); if omitted, falls back to account default cover or latest material" },
                    "images": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional inline image file paths mapped to [[IMG0]], [[IMG1]], ..."
                    }
                },
                "required": ["title"]
            }),
        ),
        schema(
            "gzh_newspic",
            "Run the gzh-image (小绿书 / 贴图) flow: upload multiple local images as permanent materials and create a WeChat `newspic` image-post draft.",
            json!({
                "type": "object",
                "properties": {
                    "account": { "type": "string", "description": "Target Official Account nickname or appid" },
                    "title": { "type": "string", "description": "Post title" },
                    "content": { "type": "string", "description": "Plain-text caption / body (UTF-8)" },
                    "images": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Ordered list of local image paths (PNG/JPG) to upload into the newspic gallery"
                    }
                },
                "required": ["title", "images"]
            }),
        ),
        schema(
            "gzh_swap_cover",
            "Replace ONLY the cover image (`thumb_media_id`) of an existing draft via `draft/update` without altering body text or creating duplicates.",
            json!({
                "type": "object",
                "properties": {
                    "account": { "type": "string", "description": "Target Official Account nickname or appid" },
                    "media_id": { "type": "string", "description": "Existing draft media_id" },
                    "cover_path": { "type": "string", "description": "Local PNG/JPG file path for the new cover" }
                },
                "required": ["media_id", "cover_path"]
            }),
        ),
        schema(
            "gzh_draft_delete",
            "Delete a draft from the Official Account draft box (e.g. cleaning up duplicates after owner confirmation).",
            json!({
                "type": "object",
                "properties": {
                    "account": { "type": "string", "description": "Target Official Account nickname or appid" },
                    "media_id": { "type": "string", "description": "Draft media_id to delete" }
                },
                "required": ["media_id"]
            }),
        ),
        schema(
            "gzh_publish",
            "Request publishing an existing draft (`freepublish/submit`). Strictly gated by the account's publish_policy (default `draft_only` refuses and directs owner to Phone GZH Assistant; `confirm` queues approval card; `auto` submits).",
            json!({
                "type": "object",
                "properties": {
                    "account": { "type": "string", "description": "Target Official Account nickname or appid" },
                    "media_id": { "type": "string", "description": "Draft media_id to publish" },
                    "title": { "type": "string", "description": "Draft title shown on approval card" }
                },
                "required": ["media_id"]
            }),
        ),
    ]
}

fn schema(name: &str, description: &str, parameters: Value) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": name,
            "description": description,
            "parameters": parameters,
        }
    })
}

fn resolve_aginx_gzh_bin() -> PathBuf {
    for cand in [
        "/var/bin/aginx-gzh",
        "/usr/bin/aginx-gzh",
        "/usr/libexec/aginx/aginx-gzh",
    ] {
        let p = PathBuf::from(cand);
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("aginx-gzh")
}

pub async fn try_execute_gzh_tool(
    ws: &Workspace,
    name: &str,
    args: &Value,
) -> Result<Option<String>> {
    if !matches!(
        name,
        "gzh_accounts"
            | "gzh_drafts"
            | "gzh_post"
            | "gzh_newspic"
            | "gzh_swap_cover"
            | "gzh_draft_delete"
            | "gzh_publish"
    ) {
        return Ok(None);
    }
    if !gzh_tools_allowed(ws) {
        bail!(
            "PermissionDenied: WeChat OA (gzh) tools are not allowed for agent '{}'",
            ws.agent_id
        );
    }

    let astr = |k: &str, def: &str| {
        args.get(k)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or(def)
            .to_string()
    };

    let mut cli_args: Vec<String> = Vec::new();
    match name {
        "gzh_accounts" => {
            cli_args.push("accounts".into());
        }
        "gzh_drafts" => {
            let kind = astr("kind", "drafts");
            let sub = match kind.as_str() {
                "published" => "published",
                "materials" => "materials",
                _ => "drafts",
            };
            cli_args.push(sub.into());
            let acc = astr("account", "");
            if !acc.is_empty() {
                cli_args.extend(["--account".into(), acc]);
            }
            let count = args
                .get("count")
                .and_then(|v| v.as_u64())
                .unwrap_or(12)
                .clamp(1, 20);
            cli_args.extend(["--count".into(), count.to_string()]);
        }
        "gzh_post" => {
            let title = astr("title", "");
            if title.is_empty() {
                bail!("gzh_post requires non-empty 'title'");
            }
            cli_args.extend(["post".into(), "--title".into(), title]);
            for (json_k, flag) in [
                ("account", "--account"),
                ("author", "--author"),
                ("digest", "--digest"),
                ("cover_path", "--cover"),
            ] {
                let v = astr(json_k, "");
                if !v.is_empty() {
                    cli_args.extend([flag.into(), v]);
                }
            }
            if let Some(md) = args.get("markdown").and_then(|v| v.as_str())
                && !md.trim().is_empty()
            {
                cli_args.extend(["--markdown".into(), md.to_string()]);
            }
            if let Some(html) = args.get("content_html").and_then(|v| v.as_str())
                && !html.trim().is_empty()
            {
                cli_args.extend(["--content-html".into(), html.to_string()]);
            }
            if let Some(arr) = args.get("images").and_then(|v| v.as_array()) {
                for it in arr {
                    if let Some(p) = it.as_str().map(str::trim)
                        && !p.is_empty()
                    {
                        cli_args.extend(["--image".into(), p.to_string()]);
                    }
                }
            }
        }
        "gzh_newspic" => {
            let title = astr("title", "");
            if title.is_empty() {
                bail!("gzh_newspic requires non-empty 'title'");
            }
            cli_args.extend(["newspic".into(), "--title".into(), title]);
            let acc = astr("account", "");
            if !acc.is_empty() {
                cli_args.extend(["--account".into(), acc]);
            }
            if let Some(c) = args.get("content").and_then(|v| v.as_str()) {
                cli_args.extend(["--content".into(), c.to_string()]);
            }
            let mut img_cnt = 0usize;
            if let Some(arr) = args.get("images").and_then(|v| v.as_array()) {
                for it in arr {
                    if let Some(p) = it.as_str().map(str::trim)
                        && !p.is_empty()
                    {
                        cli_args.extend(["--image".into(), p.to_string()]);
                        img_cnt += 1;
                    }
                }
            }
            if img_cnt == 0 {
                bail!("gzh_newspic requires at least one image path in 'images'");
            }
        }
        "gzh_swap_cover" => {
            let mid = astr("media_id", "");
            let cover = astr("cover_path", "");
            if mid.is_empty() || cover.is_empty() {
                bail!("gzh_swap_cover requires 'media_id' and 'cover_path'");
            }
            cli_args.extend([
                "swap-cover".into(),
                "--media-id".into(),
                mid,
                "--cover".into(),
                cover,
            ]);
            let acc = astr("account", "");
            if !acc.is_empty() {
                cli_args.extend(["--account".into(), acc]);
            }
        }
        "gzh_draft_delete" => {
            let mid = astr("media_id", "");
            if mid.is_empty() {
                bail!("gzh_draft_delete requires 'media_id'");
            }
            cli_args.extend(["draft-delete".into(), "--media-id".into(), mid]);
            let acc = astr("account", "");
            if !acc.is_empty() {
                cli_args.extend(["--account".into(), acc]);
            }
        }
        "gzh_publish" => {
            let mid = astr("media_id", "");
            if mid.is_empty() {
                bail!("gzh_publish requires 'media_id'");
            }
            cli_args.extend([
                "publish".into(),
                "--from-agent".into(),
                "--media-id".into(),
                mid,
            ]);
            let acc = astr("account", "");
            if !acc.is_empty() {
                cli_args.extend(["--account".into(), acc]);
            }
            let title = astr("title", "");
            if !title.is_empty() {
                cli_args.extend(["--title".into(), title]);
            }
        }
        _ => return Ok(None),
    }

    let bin = resolve_aginx_gzh_bin();
    let mut cmd = Command::new(&bin);
    cmd.args(&cli_args)
        .env("AGINX_HOME", &ws.home_dir)
        .env("BAIZE_HOME", &ws.home_dir)
        .kill_on_drop(true);
    for var in STRIPPED_VARS {
        cmd.env_remove(var);
    }

    let out = tokio::time::timeout(Duration::from_secs(GZH_TIMEOUT_SECS), cmd.output())
        .await
        .map_err(|_| anyhow!("aginx-gzh timed out after {GZH_TIMEOUT_SECS}s"))?
        .map_err(|e| anyhow!("failed to spawn {}: {e}", bin.display()))?;

    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let combined = if !stdout.is_empty() { stdout } else { stderr };
    if !out.status.success() {
        bail!("aginx-gzh failed: {combined}");
    }
    Ok(Some(baize_common::truncate_utf8_head_tail(
        &combined,
        GZH_OUTPUT_CAP_BYTES,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::Workspace;

    #[test]
    fn gzh_tools_expose_only_to_authorized_workspaces() {
        let tmp = std::env::temp_dir().join(format!("baize-gzh-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let ws_sys = Workspace::load(&tmp, "system");
        let defs = gzh_tool_definitions(&ws_sys);
        let names: Vec<&str> = defs
            .iter()
            .filter_map(|d| d["function"]["name"].as_str())
            .collect();
        assert!(names.contains(&"gzh_accounts"));
        assert!(names.contains(&"gzh_post"));
        assert!(names.contains(&"gzh_newspic"));
        assert!(names.contains(&"gzh_publish"));

        let ws_other = Workspace::load(&tmp, "guest-sandbox");
        assert!(gzh_tool_definitions(&ws_other).is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
