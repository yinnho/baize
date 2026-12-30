//! stdio MCP server：`aginx-gateway mcp-api-leg`
//!
//! 对 Claude/Codex 暴露 api-leg 工具；`tools/call` → `aginx-api run`（不带 --show-token）。
//! `admin=true` 工具不进 list；若被点名调用则拒绝（人审门）。
//! 另尊 `AGINX_API_LEG_CHANNELS` / `AGINX_API_LEG_TOOLS`（及工位注入的同名 env）收窄。

use super::api_leg::{
    engine_visible_tools_filtered, scan_legs, tool_input_schema, ApiToolMeta, ToolFilter,
};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::process::Command;

fn api_bin() -> String {
    std::env::var("AGINX_API_BIN").unwrap_or_else(|_| "/var/bin/aginx-api".into())
}

/// 阻塞跑 MCP stdio 循环（stdout 只发 JSON-RPC；日志走 stderr）。
pub fn run_stdio() -> anyhow::Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut lines = stdin.lock().lines();

    while let Some(line) = lines.next() {
        let line = line?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("mcp-api-leg: bad json: {e}");
                continue;
            }
        };
        // notification（无 id）
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        if id.is_none() {
            // notifications/initialized 等：忽略
            continue;
        }
        let id = id.unwrap();
        let result: Result<Value, (i64, String)> = match method {
            "initialize" => ok_initialize(),
            "ping" => Ok(json!({})),
            "tools/list" => ok_tools_list(),
            "tools/call" => {
                let params = msg.get("params").cloned().unwrap_or(json!({}));
                call_tool(params)
            }
            "resources/list" => Ok(json!({ "resources": [] })),
            "prompts/list" => Ok(json!({ "prompts": [] })),
            other => {
                write_err(
                    &mut stdout,
                    id,
                    -32601,
                    &format!("Method not found: {other}"),
                )?;
                continue;
            }
        };
        match result {
            Ok(v) => write_ok(&mut stdout, id, v)?,
            Err((code, message)) => write_err(&mut stdout, id, code, &message)?,
        }
    }
    Ok(())
}

fn ok_initialize() -> Result<Value, (i64, String)> {
    Ok(json!({
        "protocolVersion": "2024-11-05",
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "aginx-api-leg", "version": env!("CARGO_PKG_VERSION") }
    }))
}

fn ok_tools_list() -> Result<Value, (i64, String)> {
    let legs = scan_legs(None).map_err(|e| (-32000, e))?;
    let filter = ToolFilter::from_env();
    let visible = engine_visible_tools_filtered(&legs, &filter);
    let mut tools = Vec::new();
    for (channel, t) in visible {
        let mut desc = t.description.clone();
        if !desc.is_empty() {
            desc = format!("[{channel}] {desc}");
        } else {
            desc = format!("[{channel}] {}", t.name);
        }
        tools.push(json!({
            "name": t.name,
            "description": desc,
            "inputSchema": tool_input_schema(&t),
        }));
    }
    Ok(json!({ "tools": tools }))
}

fn call_tool(params: Value) -> Result<Value, (i64, String)> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or((-32602, "tools/call missing name".into()))?;
    let arguments = params.get("arguments").cloned().unwrap_or(json!({}));

    // 重新扫声明：admin 门 + 找 channel
    let legs = scan_legs(None).map_err(|e| (-32000, e))?;
    let mut meta: Option<(String, ApiToolMeta)> = None;
    for leg in &legs {
        if let Some(t) = leg.tools.iter().find(|t| t.name == name) {
            meta = Some((leg.channel.clone(), t.clone()));
            break;
        }
    }
    let (channel, tool) = meta.ok_or_else(|| (-32602, format!("unknown tool: {name}")))?;
    let filter = ToolFilter::from_env();
    if tool.admin && !filter.include_admin {
        return Ok(json!({
            "content": [{
                "type": "text",
                "text": format!(
                    "拒绝：`{name}` 为 admin 工具（人审门）。请在后台人工发布，或经显式 admin 通道；引擎侧不代调。"
                )
            }],
            "isError": true
        }));
    }
    if !filter.allows_channel(&channel) || !filter.allows_tool(name) {
        return Ok(json!({
            "content": [{
                "type": "text",
                "text": format!(
                    "拒绝：`{name}` 不在本会话 api-leg 过滤策略内（channel={channel}；见 AGINX_API_LEG_CHANNELS/TOOLS 或工位 dependencies）。"
                )
            }],
            "isError": true
        }));
    }

    let mut cmd = Command::new(api_bin());
    cmd.arg("run").arg(name).arg("--channel").arg(&channel);
    // 人审门路径：仅当过滤策略显式 include_admin 时透传 --admin（与
    // channel.toml publish_admin_gate 联检仍由 aginx-api 执行）。
    if tool.admin && filter.include_admin {
        cmd.arg("--admin");
    }
    // 绝不传 --show-token
    if let Some(obj) = arguments.as_object() {
        for (k, v) in obj {
            if k == "account" {
                if let Some(s) = v.as_str() {
                    if !s.is_empty() {
                        cmd.arg("--account").arg(s);
                    }
                }
                continue;
            }
            let val = match v {
                Value::String(s) => s.clone(),
                Value::Bool(b) => b.to_string(),
                Value::Number(n) => n.to_string(),
                other => format!("raw:{other}"),
            };
            cmd.arg("--param").arg(format!("{k}={val}"));
        }
    }

    let output = cmd
        .output()
        .map_err(|e| (-32000, format!("spawn aginx-api failed: {e}")))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    // 防御：若意外含 secret 关键字过长串，截断提示（不回显）
    let text = if stdout.trim().is_empty() {
        format!(
            "aginx-api exit={} stderr={}",
            output.status.code().unwrap_or(-1),
            trim_secrets(&stderr)
        )
    } else {
        trim_secrets(&stdout)
    };
    let is_err = !output.status.success();
    Ok(json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_err
    }))
}

fn trim_secrets(s: &str) -> String {
    // aginx-api 默认已打码；此处只做粗防：超长单行截断
    let mut out = String::new();
    for line in s.lines() {
        if line.len() > 4000 {
            out.push_str(&line[..4000]);
            out.push_str("…(truncated)");
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

fn write_ok(out: &mut impl Write, id: Value, result: Value) -> anyhow::Result<()> {
    let msg = json!({ "jsonrpc": "2.0", "id": id, "result": result });
    writeln!(out, "{}", serde_json::to_string(&msg)?)?;
    out.flush()?;
    Ok(())
}

fn write_err(out: &mut impl Write, id: Value, code: i64, message: &str) -> anyhow::Result<()> {
    let msg = json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    });
    writeln!(out, "{}", serde_json::to_string(&msg)?)?;
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn tools_list_json_contains_weixin_mp() {
        let _g = crate::acp::adapter::api_leg::env_test_lock();
        let tmp = tempfile::tempdir().unwrap();
        let ch = tmp.path().join("weixin-oa/leg");
        std::fs::create_dir_all(&ch).unwrap();
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/acp/adapter/testdata/api-leg.toml"),
            ch.join("api-leg.toml"),
        )
        .unwrap();
        std::env::set_var("AGINX_CHANNELS_ROOT", tmp.path());
        std::env::remove_var("AGINX_API_LEG_TOOLS");
        std::env::remove_var("AGINX_API_LEG_CHANNELS");
        let listed = ok_tools_list().expect("list");
        let tools = listed["tools"].as_array().unwrap();
        let names: Vec<&str> = tools
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"weixin_mp_token"));
        assert!(names.contains(&"weixin_mp_draft_add"));
        assert!(!names.contains(&"weixin_mp_freepublish_submit"));

        // 更细过滤：只放 draft_add → list 差异可复现
        std::env::set_var("AGINX_API_LEG_TOOLS", "weixin_mp_draft_add");
        let listed2 = ok_tools_list().expect("list filtered");
        std::env::remove_var("AGINX_API_LEG_TOOLS");
        std::env::remove_var("AGINX_CHANNELS_ROOT");
        let names2: Vec<&str> = listed2["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names2, vec!["weixin_mp_draft_add"]);
        assert!(!names2.contains(&"weixin_mp_token"));
    }
}
