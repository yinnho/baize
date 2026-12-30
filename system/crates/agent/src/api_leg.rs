//! D17 declarative `api-leg.toml` scanner and minimum-privilege `aginx-api` bridge.
//!
//! Security & architecture invariants (NATIVE-AGENT.md §3 & §6 Knife 2):
//! 1. Scans `<home>/channels/*/leg/api-leg.toml` directly into OpenAI `tools` JSON Schema.
//! 2. `admin = true` tools (e.g. publish/delete/spend) are NEVER exposed in default `tools[]`
//!    and are hard-rejected with `PermissionDenied` even if the model forges the tool name.
//! 3. Execution spawns `aginx-api run` in a child process with stripped brain secrets so
//!    `aginx-agent` memory never touches third-party channel credentials in `secretd`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::process::Command;

use crate::workspace::Workspace;

const API_TIMEOUT_SECS: u64 = 60;

#[derive(Debug, Clone, Deserialize)]
struct LegFile {
    #[serde(default)]
    tool: Vec<LegToolRaw>,
}

#[derive(Debug, Clone, Deserialize)]
struct LegToolRaw {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    params: HashMap<String, LegParamRaw>,
    #[serde(default)]
    admin: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct LegParamRaw {
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DiscoveredApiTool {
    pub channel: String,
    pub name: String,
    pub description: String,
    pub params: HashMap<String, (String, bool, Option<String>)>,
    pub admin: bool,
}

/// Scan `<home_dir>/channels/*/leg/api-leg.toml` for all declared D17 tools.
pub fn scan_api_tools(home_dir: &Path) -> Vec<DiscoveredApiTool> {
    let channels_dir = home_dir.join("channels");
    let Ok(rd) = fs::read_dir(&channels_dir) else {
        return Vec::new();
    };

    let mut ch_dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    ch_dirs.sort();

    let mut out = Vec::new();
    for ch_dir in ch_dirs {
        let Some(channel) = ch_dir.file_name().and_then(|s| s.to_str()).map(String::from) else {
            continue;
        };
        let leg_path = ch_dir.join("leg/api-leg.toml");
        if !leg_path.is_file() {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&leg_path) else {
            continue;
        };
        let Ok(parsed) = toml::from_str::<LegFile>(&raw) else {
            tracing::warn!("skipping malformed api-leg.toml at {}", leg_path.display());
            continue;
        };
        for t in parsed.tool {
            let params = t
                .params
                .into_iter()
                .map(|(k, p)| {
                    (
                        k,
                        (
                            p.kind.unwrap_or_else(|| "string".to_string()),
                            p.required,
                            p.description,
                        ),
                    )
                })
                .collect();
            out.push(DiscoveredApiTool {
                channel: channel.clone(),
                name: t.name,
                description: t.description,
                params,
                admin: t.admin,
            });
        }
    }
    out
}

/// Filter discovered tools by workspace `policy.toml` (`api_legs` / `api_tools`).
fn is_allowed_by_workspace(ws: &Workspace, tool: &DiscoveredApiTool) -> bool {
    if !ws.policy.api_legs.is_empty() && !ws.policy.api_legs.iter().any(|l| l == &tool.channel) {
        return false;
    }
    if !ws.policy.api_tools.is_empty() && !ws.policy.api_tools.iter().any(|n| n == &tool.name) {
        return false;
    }
    true
}

/// Build OpenAI `tools` JSON Schema definitions for all allowed, non-admin D17 tools.
pub fn api_tool_definitions(ws: &Workspace) -> Vec<Value> {
    let mut defs = Vec::new();
    for t in scan_api_tools(&ws.home_dir) {
        // Hard invariant: admin=true tools are NEVER exposed in default model tools[]
        if t.admin || !is_allowed_by_workspace(ws, &t) {
            continue;
        }

        let mut props = serde_json::Map::new();
        let mut required = Vec::new();
        // Optional account selector for multi-account channels
        props.insert(
            "account".to_string(),
            json!({ "type": "string", "description": "Optional account id or nickname" }),
        );

        let mut param_keys: Vec<&String> = t.params.keys().collect();
        param_keys.sort();
        for k in param_keys {
            let (kind, req, desc) = &t.params[k];
            let json_type = match kind.as_str() {
                "int" | "integer" => "integer",
                "number" | "float" => "number",
                "bool" | "boolean" => "boolean",
                "object" => "object",
                "array" => "array",
                _ => "string",
            };
            let mut schema = json!({ "type": json_type });
            if let Some(d) = desc {
                schema["description"] = Value::String(d.clone());
            }
            props.insert(k.clone(), schema);
            if *req {
                required.push(Value::String(k.clone()));
            }
        }

        let desc = if t.description.is_empty() {
            format!("D17 API leg tool ({})", t.channel)
        } else {
            format!("[{}] {}", t.channel, t.description)
        };

        defs.push(json!({
            "type": "function",
            "function": {
                "name": t.name,
                "description": desc,
                "parameters": {
                    "type": "object",
                    "properties": props,
                    "required": required,
                }
            }
        }));
    }
    defs
}

/// Attempt to execute a D17 API leg tool by name.
/// Returns `Ok(None)` if `name` is not a declared API leg tool.
/// Returns `Err(PermissionDenied)` if the tool is `admin = true` or disallowed by workspace.
pub async fn try_execute_api_tool(
    ws: &Workspace,
    name: &str,
    args: &Value,
) -> Result<Option<String>> {
    let tools = scan_api_tools(&ws.home_dir);
    let Some(tool) = tools.into_iter().find(|t| t.name == name) else {
        return Ok(None);
    };

    if tool.admin {
        bail!(
            "PermissionDenied: D17 tool '{}' (channel '{}') is marked admin=true and requires explicit owner approval",
            tool.name,
            tool.channel
        );
    }
    if !is_allowed_by_workspace(ws, &tool) {
        bail!(
            "PermissionDenied: D17 tool '{}' is not allowed for agent '{}'",
            tool.name,
            ws.agent_id
        );
    }

    let bin = resolve_aginx_api_bin();
    let mut cmd = Command::new(&bin);
    cmd.arg("run")
        .arg(&tool.name)
        .arg("--channel")
        .arg(&tool.channel)
        .env("AGINX_HOME", &ws.home_dir)
        .env_remove("BAIZE_LLM_API_KEY")
        .env_remove("AGINXBRAIN_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("ANTHROPIC_API_KEY");

    if let Some(obj) = args.as_object() {
        if let Some(acct) = obj.get("account").and_then(|v| v.as_str())
            && !acct.trim().is_empty() {
                cmd.arg("--account").arg(acct.trim());
            }
        let mut keys: Vec<&String> = obj.keys().filter(|k| k.as_str() != "account").collect();
        keys.sort();
        for k in keys {
            let v = &obj[k];
            let encoded = match v {
                Value::String(s) => format!("{k}={s}"),
                other => format!("{k}=raw:{other}"),
            };
            cmd.arg("--param").arg(encoded);
        }
    }

    let output = tokio::time::timeout(Duration::from_secs(API_TIMEOUT_SECS), cmd.output())
        .await
        .map_err(|_| anyhow!("aginx-api timed out after {API_TIMEOUT_SECS}s"))?
        .map_err(|e| anyhow!("failed to spawn {}: {e}", bin.display()))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        bail!(
            "aginx-api exited with {}: {}",
            output.status.code().unwrap_or(-1),
            if !stderr.is_empty() { stderr } else { stdout }
        );
    }
    Ok(Some(stdout))
}

fn resolve_aginx_api_bin() -> PathBuf {
    if let Ok(p) = std::env::var("AGINX_API_BIN")
        && !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    for cand in ["/var/bin/aginx-api", "/usr/bin/aginx-api"] {
        if Path::new(cand).is_file() {
            return PathBuf::from(cand);
        }
    }
    PathBuf::from("aginx-api")
}
