//! 把 api-leg `[[tool]]` 注入引擎方言（Claude `--mcp-config` / Codex `-c mcp_servers…`）。
//!
//! MCP server 进程 = 本二进制 `mcp-api-leg` 子命令（stdio），调用转 `aginx-api run`。

use super::api_leg::{channels_root, engine_visible_tools_filtered, scan_legs_at, ToolFilter};
use super::translate::OutputFormat;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static MCP_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// 注入结果：可能改写 argv，并保留临时 mcp-config 路径以免被过早删（Drop 时清理）。
#[derive(Debug)]
#[allow(dead_code)]
pub struct InjectedMcp {
    pub config_path: Option<PathBuf>,
    pub tool_names: Vec<String>,
}

impl Drop for InjectedMcp {
    fn drop(&mut self) {
        if let Some(ref p) = self.config_path {
            let _ = std::fs::remove_file(p);
        }
    }
}

impl InjectedMcp {
    pub fn empty() -> Self {
        Self {
            config_path: None,
            tool_names: Vec::new(),
        }
    }
}

fn api_bin() -> String {
    std::env::var("AGINX_API_BIN").unwrap_or_else(|_| "/var/bin/aginx-api".into())
}

fn gateway_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("aginx-gateway"))
}

fn filter_env_map(filter: &ToolFilter) -> serde_json::Map<String, serde_json::Value> {
    let mut env = serde_json::Map::new();
    env.insert("AGINX_API_BIN".into(), json!(api_bin()));
    if let Ok(root) = std::env::var("AGINX_CHANNELS_ROOT") {
        if !root.is_empty() {
            env.insert("AGINX_CHANNELS_ROOT".into(), json!(root));
        }
    }
    if let Ok(home) = std::env::var("AGINX_HOME") {
        if !home.is_empty() {
            env.insert("AGINX_HOME".into(), json!(home));
        }
    }
    if let Some(ref cs) = filter.channels {
        env.insert("AGINX_API_LEG_CHANNELS".into(), json!(cs.join(",")));
    }
    if let Some(ref ts) = filter.tools {
        env.insert("AGINX_API_LEG_TOOLS".into(), json!(ts.join(",")));
    }
    if filter.include_admin {
        env.insert("AGINX_API_LEG_INCLUDE_ADMIN".into(), json!("1"));
    }
    env
}

/// 生成 Claude Desktop 形 MCP JSON，并返回可见工具名。
pub fn write_claude_mcp_config(
    path: &Path,
    legs_ok: bool,
    filter: &ToolFilter,
) -> Result<Vec<String>, String> {
    let legs = if legs_ok {
        scan_legs_at(&channels_root(), None)?
    } else {
        Vec::new()
    };
    let visible = engine_visible_tools_filtered(&legs, filter);
    let names: Vec<String> = visible.iter().map(|(_, t)| t.name.clone()).collect();

    let exe = gateway_exe();
    let env = filter_env_map(filter);

    let doc = json!({
        "mcpServers": {
            "aginx-api-leg": {
                "command": exe.to_string_lossy(),
                "args": ["mcp-api-leg"],
                "env": env
            }
        }
    });
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path).map_err(|e| e.to_string())?;
    use std::io::Write;
    f.write_all(&bytes).map_err(|e| e.to_string())?;
    Ok(names)
}

/// 按方言改写 spawn argv：Claude 加 `--mcp-config`；Codex 加 `-c mcp_servers…`。
/// `workspace` = 分身工位（读 agent.toml dependencies 做细过滤）；None=仅 env/默认。
pub fn inject_engine_args(
    output: OutputFormat,
    args: &mut Vec<String>,
    workspace: Option<&Path>,
) -> InjectedMcp {
    let filter = ToolFilter::resolve(workspace);
    match output {
        OutputFormat::ClaudeStreamJson => inject_claude(args, &filter),
        OutputFormat::CodexExecJson => inject_codex(args, &filter),
        OutputFormat::Raw => InjectedMcp::empty(),
    }
}

fn inject_claude(args: &mut Vec<String>, filter: &ToolFilter) -> InjectedMcp {
    // 已有 --mcp-config 则不抢用户/名册配置
    if args.iter().any(|a| a == "--mcp-config") {
        return InjectedMcp::empty();
    }
    let legs = match scan_legs_at(&channels_root(), None) {
        Ok(l) if !engine_visible_tools_filtered(&l, filter).is_empty() => l,
        Ok(_) => {
            tracing::debug!("api-leg: no engine-visible tools after filter; skip MCP inject");
            return InjectedMcp::empty();
        }
        Err(e) => {
            tracing::debug!(error = %e, "api-leg: scan failed; skip MCP inject");
            return InjectedMcp::empty();
        }
    };
    let _ = legs;
    let seq = MCP_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "aginx-mcp-api-leg-{}-{}.json",
        std::process::id(),
        seq
    ));
    let names = match write_claude_mcp_config(&path, true, filter) {
        Ok(n) => n,
        Err(e) => {
            tracing::warn!(error = %e, "api-leg: write mcp-config failed");
            return InjectedMcp::empty();
        }
    };
    args.push("--mcp-config".into());
    args.push(path.to_string_lossy().into_owned());
    tracing::info!(
        tools = ?names,
        filter_channels = ?filter.channels,
        filter_tools = ?filter.tools,
        config = %path.display(),
        "api-leg: injected Claude --mcp-config"
    );
    InjectedMcp {
        config_path: Some(path),
        tool_names: names,
    }
}

fn inject_codex(args: &mut Vec<String>, filter: &ToolFilter) -> InjectedMcp {
    let legs = match scan_legs_at(&channels_root(), None) {
        Ok(l) if !engine_visible_tools_filtered(&l, filter).is_empty() => l,
        _ => return InjectedMcp::empty(),
    };
    let names: Vec<String> = engine_visible_tools_filtered(&legs, filter)
        .into_iter()
        .map(|(_, t)| t.name)
        .collect();
    let exe = gateway_exe();
    let exe_s = exe.to_string_lossy();
    let cmd_ov = format!(r#"mcp_servers.aginx-api-leg.command="{exe_s}""#);
    let args_ov = r#"mcp_servers.aginx-api-leg.args=["mcp-api-leg"]"#.to_string();
    args.push("-c".into());
    args.push(cmd_ov);
    args.push("-c".into());
    args.push(args_ov);
    // 把过滤策略打进 MCP 子进程 env
    let mut env_parts = Vec::new();
    if let Ok(api) = std::env::var("AGINX_API_BIN") {
        env_parts.push(format!(r#"AGINX_API_BIN="{api}""#));
    }
    if let Some(ref cs) = filter.channels {
        env_parts.push(format!(r#"AGINX_API_LEG_CHANNELS="{}""#, cs.join(",")));
    }
    if let Some(ref ts) = filter.tools {
        env_parts.push(format!(r#"AGINX_API_LEG_TOOLS="{}""#, ts.join(",")));
    }
    if !env_parts.is_empty() {
        args.push("-c".into());
        args.push(format!(
            "mcp_servers.aginx-api-leg.env={{{}}}",
            env_parts.join(", ")
        ));
    }
    tracing::info!(tools = ?names, "api-leg: injected Codex mcp_servers overrides");
    InjectedMcp {
        config_path: None,
        tool_names: names,
    }
}

/// 仅供测试/验收：列出将注入的工具名（不写文件）。
#[allow(dead_code)]
pub fn list_injectable_tool_names(workspace: Option<&Path>) -> Result<Vec<String>, String> {
    let filter = ToolFilter::resolve(workspace);
    let legs = scan_legs_at(&channels_root(), None)?;
    Ok(engine_visible_tools_filtered(&legs, &filter)
        .into_iter()
        .map(|(_, t)| t.name)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acp::adapter::translate::OutputFormat;
    #[test]
    fn claude_inject_adds_mcp_config_when_legs_present() {
        let _g = crate::acp::adapter::api_leg::env_test_lock();
        std::env::remove_var("AGINX_API_LEG_TOOLS");
        std::env::remove_var("AGINX_API_LEG_CHANNELS");
        let tmp = tempfile::tempdir().unwrap();
        let ch = tmp.path().join("weixin-oa/leg");
        std::fs::create_dir_all(&ch).unwrap();
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/acp/adapter/testdata/api-leg.toml"),
            ch.join("api-leg.toml"),
        )
        .unwrap();
        std::env::set_var("AGINX_CHANNELS_ROOT", tmp.path());

        let mut args = vec![
            "--dangerously-skip-permissions".into(),
            "--print".into(),
            "--output-format".into(),
            "stream-json".into(),
        ];
        let inj = inject_engine_args(OutputFormat::ClaudeStreamJson, &mut args, None);
        std::env::remove_var("AGINX_CHANNELS_ROOT");

        assert!(
            args.iter().any(|a| a == "--mcp-config"),
            "args={args:?} tools={:?}",
            inj.tool_names
        );
        assert!(inj.tool_names.iter().any(|n| n == "weixin_mp_token"));
        assert!(inj.tool_names.iter().any(|n| n == "weixin_mp_draft_add"));
        assert!(!inj.tool_names.iter().any(|n| n == "weixin_mp_freepublish_submit"));
        let cfg = inj.config_path.as_ref().expect("config path").clone();
        let text = std::fs::read_to_string(&cfg).unwrap();
        assert!(text.contains("mcp-api-leg"));
        assert!(text.contains("aginx-api-leg"));
        drop(inj);
        assert!(!cfg.exists(), "InjectedMcp Drop must clean up temp config");
    }

    #[test]
    fn raw_dialect_skips_inject() {
        let mut args = vec!["--print".into()];
        let inj = inject_engine_args(OutputFormat::Raw, &mut args, None);
        assert!(inj.tool_names.is_empty());
        assert_eq!(args, vec!["--print"]);
    }
}
