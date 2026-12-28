//! Native sandboxed Douyin Assistant tools for `aginx-agent`, delegating to `/var/bin/aginx-dy`.
//!
//! Unifies:
//! 1. Anti-algorithm radar (`dy_trending`, `dy_search`, `dy_radar`)
//! 2. 30s viral breakdown + on-device offline ASR transcript (`dy_parse`, `dy_library`, `dy_save_breakdown`)
//! 3. Direct cross-platform handoff to `gzh_post` / `gzh_newspic` using extracted transcript + cover image!
//!
//! Security boundary: read-only public collection + local storage; `/home/dy/.cookie` is isolated
//! from agent file reads and brain secrets are stripped from child processes.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use tokio::process::Command;

use crate::workspace::Workspace;

const DY_TIMEOUT_SECS: u64 = 180; // Allows MP4 download + offline sherpa-onnx ASR transcription
const DY_OUTPUT_CAP_BYTES: usize = 20 * 1024;

const STRIPPED_VARS: &[&str] = &[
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

fn dy_tools_allowed(ws: &Workspace) -> bool {
    ws.agent_id == "system"
        || ws
            .policy
            .api_legs
            .iter()
            .any(|l| l == "douyin" || l == "dy")
        || ws.policy.api_tools.iter().any(|t| t.starts_with("dy_"))
}

fn dy_bin_path() -> PathBuf {
    if let Ok(p) = std::env::var("AGINX_DY_BIN")
        && !p.trim().is_empty()
    {
        return PathBuf::from(p);
    }
    for cand in ["/var/bin/aginx-dy", "/usr/bin/aginx-dy"] {
        if std::path::Path::new(cand).is_file() {
            return PathBuf::from(cand);
        }
    }
    PathBuf::from("aginx-dy")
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

pub fn dy_tool_definitions(ws: &Workspace) -> Vec<Value> {
    if !dy_tools_allowed(ws) {
        return Vec::new();
    }
    vec![
        fn_schema(
            "dy_trending",
            "拉取实时抖音热榜 Top 50 与上升榜（零登录），并自动标注命中用户关注雷达的热点。用于「白泽替我刷抖音」反算法情报流与选题发现。",
            json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "返回条数（1-50，默认 25）" },
                    "filter": { "type": "string", "description": "可选过滤关键词，例如 AI / 广州 / 科技" }
                }
            }),
        ),
        fn_schema(
            "dy_search",
            "按主题关键词搜索实时在架抖音视频，返回真实标题、话题、作者、点赞/评论/收藏/转发四维数据与链接。",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "搜索主题关键词" },
                    "limit": { "type": "integer", "description": "返回视频条数（1-6，默认 4）" }
                },
                "required": ["query"]
            }),
        ),
        fn_schema(
            "dy_parse",
            "解析任意抖音分享口令、v.douyin.com 短链、网页视频链接或作品 ID 并保存到拆解库。开启 download+transcribe 可下载无水印高清 MP4 与封面图（/home/files/douyin/）并用本机离线 aginx-asr 抽出真实中文口播逐字稿，随后可直接配合 gzh_post 改写进公众号草稿箱。",
            json!({
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "抖音分享口令、v.douyin.com 短链、视频链接或 18-20 位作品 ID" },
                    "download": { "type": "boolean", "description": "是否下载无水印 MP4 与封面到本地（默认 true）" },
                    "transcribe": { "type": "boolean", "description": "是否调用离线 aginx-asr 提取中文口播逐字稿（默认 false；拆爆款或转写公众号时设为 true）" }
                },
                "required": ["input"]
            }),
        ),
        fn_schema(
            "dy_library",
            "查看本地抖音拆解库列表，或按 aweme_id 读取单条作品的完整口播逐字稿、封面路径、本地视频路径与历史拆解报告。",
            json!({
                "type": "object",
                "properties": {
                    "aweme_id": { "type": "string", "description": "可选；传了则读取该作品完整详情，不传则列出最近拆解库" },
                    "limit": { "type": "integer", "description": "列表条数（默认 20）" }
                }
            }),
        ),
        fn_schema(
            "dy_save_breakdown",
            "把白泽分析好的抖音爆款拆解报告（黄金 3 秒钩子 + 节奏结构 + 可复用脚本）或已推送公众号草稿备注写入拆解库卡片，手机「抖音助手」界面立即展示。",
            json!({
                "type": "object",
                "properties": {
                    "aweme_id": { "type": "string", "description": "作品 ID" },
                    "hook_3s": { "type": "string", "description": "一句话概括黄金 3 秒钩子" },
                    "markdown": { "type": "string", "description": "结构化爆款拆解 Markdown（结构/节奏/情绪点/可复用脚本文案）" },
                    "pushed_gzh": { "type": "string", "description": "可选：已转写落入的公众号名称及草稿说明，如 AginxOS 草稿箱" }
                },
                "required": ["aweme_id", "markdown"]
            }),
        ),
        fn_schema(
            "dy_radar",
            "管理反算法「关注雷达」主题词或一键巡检（action: list | add | remove | scan）。",
            json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "description": "list | add | remove | scan（默认 list）" },
                    "topic": { "type": "string", "description": "add / remove / scan 时的主题关键词" }
                }
            }),
        ),
    ]
}

fn sarg<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
}

pub async fn try_execute_dy_tool(
    ws: &Workspace,
    name: &str,
    args: &Value,
) -> Result<Option<String>> {
    if !name.starts_with("dy_") {
        return Ok(None);
    }
    if !dy_tools_allowed(ws) {
        bail!("PermissionDenied: agent '{}' is not authorized for Douyin tools", ws.agent_id);
    }

    let mut argv: Vec<String> = Vec::new();
    match name {
        "dy_trending" => {
            argv.push("trending".into());
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(25)
                .clamp(1, 50);
            argv.extend(["--limit".into(), limit.to_string()]);
            let filter = sarg(args, "filter");
            if !filter.is_empty() {
                argv.extend(["--filter".into(), filter.into()]);
            }
        }
        "dy_search" => {
            let query = sarg(args, "query");
            if query.is_empty() {
                bail!("missing 'query'");
            }
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(4)
                .clamp(1, 6);
            argv.extend(["search".into(), query.into(), "--limit".into(), limit.to_string()]);
        }
        "dy_parse" => {
            let input = sarg(args, "input");
            if input.is_empty() {
                bail!("missing 'input'");
            }
            argv.extend(["parse".into(), input.into()]);
            if args.get("download").and_then(|v| v.as_bool()).unwrap_or(true) {
                argv.push("--download".into());
            }
            if args
                .get("transcribe")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                argv.push("--transcribe".into());
            }
        }
        "dy_library" => {
            let id = sarg(args, "aweme_id");
            if !id.is_empty() {
                argv.extend(["show".into(), id.into()]);
            } else {
                let limit = args
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20)
                    .clamp(1, 50);
                argv.extend(["library".into(), "--limit".into(), limit.to_string()]);
            }
        }
        "dy_save_breakdown" => {
            let id = sarg(args, "aweme_id");
            let md = args.get("markdown").and_then(|v| v.as_str()).unwrap_or("");
            if id.is_empty() || md.trim().is_empty() {
                bail!("missing 'aweme_id' or 'markdown'");
            }
            argv.extend(["save-breakdown".into(), id.into()]);
            let hook = sarg(args, "hook_3s");
            if !hook.is_empty() {
                argv.extend(["--hook".into(), hook.into()]);
            }
            argv.extend(["--markdown".into(), md.to_string()]);
            let pushed = sarg(args, "pushed_gzh");
            if !pushed.is_empty() {
                argv.extend(["--pushed-gzh".into(), pushed.into()]);
            }
        }
        "dy_radar" => {
            let action = sarg(args, "action");
            let topic = sarg(args, "topic");
            match action {
                "" | "list" => argv.push("radar".into()),
                "add" => {
                    if topic.is_empty() {
                        bail!("missing 'topic' for radar add");
                    }
                    argv.extend(["radar-add".into(), topic.into()]);
                }
                "remove" => {
                    if topic.is_empty() {
                        bail!("missing 'topic' for radar remove");
                    }
                    argv.extend(["radar-remove".into(), topic.into()]);
                }
                "scan" => {
                    argv.push("radar-scan".into());
                    if !topic.is_empty() {
                        argv.extend(["--topic".into(), topic.into()]);
                    }
                }
                other => bail!("unsupported dy_radar action: {other}"),
            }
        }
        _ => return Ok(None),
    }

    let mut cmd = Command::new(dy_bin_path());
    cmd.args(&argv)
        .env("AGINX_HOME", &ws.home_dir)
        .env("BAIZE_HOME", &ws.home_dir)
        .kill_on_drop(true);
    for var in STRIPPED_VARS {
        cmd.env_remove(var);
    }

    let output = tokio::time::timeout(Duration::from_secs(DY_TIMEOUT_SECS), cmd.output())
        .await
        .map_err(|_| anyhow!("aginx-dy timed out after {DY_TIMEOUT_SECS}s"))?
        .map_err(|e| anyhow!("failed to spawn aginx-dy: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let combined = if stdout.trim().is_empty() {
        stderr
    } else if stderr.trim().is_empty() {
        stdout
    } else {
        format!("{stdout}\n{stderr}")
    };

    if !output.status.success() {
        bail!(
            "{}",
            baize_common::truncate_utf8_head_tail(&combined, DY_OUTPUT_CAP_BYTES)
        );
    }
    Ok(Some(baize_common::truncate_utf8_head_tail(
        &combined,
        DY_OUTPUT_CAP_BYTES,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::Workspace;

    #[test]
    fn dy_tools_expose_only_to_authorized_workspaces() {
        let tmp = std::env::temp_dir().join(format!("baize-dy-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let ws_sys = Workspace::load(&tmp, "system");
        let defs = dy_tool_definitions(&ws_sys);
        let names: Vec<&str> = defs
            .iter()
            .filter_map(|d| d["function"]["name"].as_str())
            .collect();
        assert!(names.contains(&"dy_trending"));
        assert!(names.contains(&"dy_search"));
        assert!(names.contains(&"dy_parse"));
        assert!(names.contains(&"dy_library"));
        assert!(names.contains(&"dy_save_breakdown"));
        assert!(names.contains(&"dy_radar"));

        let ws_other = Workspace::load(&tmp, "guest-sandbox");
        assert!(dy_tool_definitions(&ws_other).is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
