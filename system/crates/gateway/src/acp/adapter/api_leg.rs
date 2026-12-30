//! 从 `channels/*/leg/api-leg.toml` 加载 `[[tool]]`（引擎注入用，轻量解析）。
//!
//! 与 baize `aginx-api` 同形：文件系统=注册表。本模块只抽 name/description/params/admin，
//! 真 HTTP / secretd 仍由 `/var/bin/aginx-api run` 执行。

use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// 频道根：`AGINX_CHANNELS_ROOT`，否则 `{AGINX_HOME|/home}/channels`。
pub fn channels_root() -> PathBuf {
    if let Ok(p) = std::env::var("AGINX_CHANNELS_ROOT") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    let home = std::env::var("AGINX_HOME").unwrap_or_else(|_| "/home".into());
    PathBuf::from(home).join("channels")
}

#[derive(Debug, Clone)]
pub struct ApiLeg {
    pub channel: String,
    #[allow(dead_code)]
    pub path: PathBuf,
    pub tools: Vec<ApiToolMeta>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiToolMeta {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub admin: bool,
    #[serde(default)]
    pub params: HashMap<String, ParamMeta>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ParamMeta {
    #[serde(default, rename = "type")]
    pub type_name: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LegFile {
    #[serde(default)]
    tool: Vec<ApiToolMeta>,
}

pub fn load_leg(path: &Path, channel: &str) -> Result<ApiLeg, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let file: LegFile =
        toml::from_str(&text).map_err(|e| format!("parse {}: {e}", path.display()))?;
    Ok(ApiLeg {
        channel: channel.to_string(),
        path: path.to_path_buf(),
        tools: file.tool,
    })
}

/// 扫给定 root 下 `*/leg/api-leg.toml`。
pub fn scan_legs_at(root: &Path, only: Option<&str>) -> Result<Vec<ApiLeg>, String> {
    let rd = std::fs::read_dir(root).map_err(|e| format!("channels root {}: {e}", root.display()))?;
    let mut out = Vec::new();
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if let Some(only) = only {
            if name != only {
                continue;
            }
        }
        if !ent.path().is_dir() {
            continue;
        }
        let leg_path = ent.path().join("leg").join("api-leg.toml");
        if !leg_path.is_file() {
            continue;
        }
        out.push(load_leg(&leg_path, &name)?);
    }
    out.sort_by(|a, b| a.channel.cmp(&b.channel));
    Ok(out)
}

/// 扫 `channels/*/leg/api-leg.toml`（root=`channels_root()`）。
pub fn scan_legs(only: Option<&str>) -> Result<Vec<ApiLeg>, String> {
    scan_legs_at(&channels_root(), only)
}

/// 引擎可见工具：默认**排除** `admin=true`（人审门；AI 不得自动调 freepublish）。
/// 无额外 allowlist 时等价于全频道非 admin 集。
#[allow(dead_code)]
pub fn engine_visible_tools(legs: &[ApiLeg]) -> Vec<(String, ApiToolMeta)> {
    engine_visible_tools_filtered(legs, &ToolFilter::default())
}

/// 引擎面工具过滤策略（比「仅拒 admin」更细）。
///
/// 解析序（后者覆盖前者的「未设」；已设字段不互相覆盖）：
/// 1. 环境变量：`AGINX_API_LEG_CHANNELS`（逗号频道名）、
///    `AGINX_API_LEG_TOOLS`（逗号工具名 allowlist）、
///    `AGINX_API_LEG_INCLUDE_ADMIN=1`（罕见；默认仍拒 admin）
/// 2. 工位 `agent.toml` / `template.json` 的 `dependencies.api_legs` /
///    `dependencies.api_tools`（D17 名册项声明）
///
/// `api_legs` 可写频道名（`weixin-oa`）或腿文件路径（取父频道目录名）。
/// 空 allowlist = 不额外收窄（仍走 admin 门）。
#[derive(Debug, Clone, Default)]
pub struct ToolFilter {
    pub channels: Option<Vec<String>>,
    pub tools: Option<Vec<String>>,
    pub include_admin: bool,
}

impl ToolFilter {
    pub fn from_env() -> Self {
        let channels = parse_csv_env("AGINX_API_LEG_CHANNELS");
        let tools = parse_csv_env("AGINX_API_LEG_TOOLS");
        let include_admin = matches!(
            std::env::var("AGINX_API_LEG_INCLUDE_ADMIN").as_deref(),
            Ok("1") | Ok("true") | Ok("TRUE") | Ok("yes")
        );
        Self {
            channels,
            tools,
            include_admin,
        }
    }

    /// 从工位目录读 `agent.toml` 或 `template.json` 的 dependencies，再叠 env。
    pub fn resolve(workspace: Option<&Path>) -> Self {
        let mut f = Self::default();
        if let Some(ws) = workspace {
            if let Some(w) = load_workspace_deps(ws) {
                f = w;
            }
        }
        let env = Self::from_env();
        if env.channels.is_some() {
            f.channels = env.channels;
        }
        if env.tools.is_some() {
            f.tools = env.tools;
        }
        if env.include_admin {
            f.include_admin = true;
        }
        f
    }

    pub fn allows_channel(&self, channel: &str) -> bool {
        match &self.channels {
            None => true,
            Some(cs) if cs.is_empty() => true,
            Some(cs) => cs.iter().any(|c| c == channel),
        }
    }

    pub fn allows_tool(&self, name: &str) -> bool {
        match &self.tools {
            None => true,
            Some(ts) if ts.is_empty() => true,
            Some(ts) => ts.iter().any(|t| t == name),
        }
    }
}

fn parse_csv_env(key: &str) -> Option<Vec<String>> {
    let Ok(raw) = std::env::var(key) else {
        return None;
    };
    if raw.trim().is_empty() {
        return Some(Vec::new());
    }
    Some(
        raw.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
    )
}

fn channel_from_leg_ref(s: &str) -> String {
    let p = Path::new(s);
    // .../channels/<chan>/leg/api-leg.toml → <chan>
    if let Some(chan) = p
        .parent() // leg/
        .and_then(|leg| leg.parent()) // <chan>
        .and_then(|c| c.file_name())
        .and_then(|n| n.to_str())
    {
        if p.extension().and_then(|e| e.to_str()) == Some("toml")
            || p.file_name().and_then(|n| n.to_str()) == Some("api-leg.toml")
            || s.contains('/')
        {
            return chan.to_string();
        }
    }
    // bare channel name
    s.trim_matches('/').rsplit('/').next().unwrap_or(s).to_string()
}

#[derive(Debug, Deserialize, Default)]
struct DepsFile {
    #[serde(default)]
    dependencies: DepsBlock,
}

#[derive(Debug, Deserialize, Default)]
struct DepsBlock {
    #[serde(default)]
    api_legs: Vec<String>,
    #[serde(default)]
    api_tools: Vec<String>,
}

fn load_workspace_deps(workspace: &Path) -> Option<ToolFilter> {
    let candidates = [
        workspace.join("agent.toml"),
        workspace.join("template.json"),
    ];
    for path in candidates {
        if !path.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&path).ok()?;
        let deps = if path.extension().and_then(|e| e.to_str()) == Some("json") {
            let v: serde_json::Value = serde_json::from_str(&text).ok()?;
            let d = v.get("dependencies")?;
            DepsBlock {
                api_legs: d
                    .get("api_legs")
                    .and_then(|x| x.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|i| i.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default(),
                api_tools: d
                    .get("api_tools")
                    .and_then(|x| x.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|i| i.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        } else {
            toml::from_str::<DepsFile>(&text).ok()?.dependencies
        };
        if deps.api_legs.is_empty() && deps.api_tools.is_empty() {
            continue;
        }
        let channels = if deps.api_legs.is_empty() {
            None
        } else {
            Some(
                deps.api_legs
                    .iter()
                    .map(|s| channel_from_leg_ref(s))
                    .collect(),
            )
        };
        let tools = if deps.api_tools.is_empty() {
            None
        } else {
            Some(deps.api_tools)
        };
        return Some(ToolFilter {
            channels,
            tools,
            include_admin: false,
        });
    }
    None
}

/// 按 [`ToolFilter`] 收窄；默认仍排除 `admin=true`（除非 include_admin）。
#[allow(dead_code)]
pub fn engine_visible_tools_filtered(
    legs: &[ApiLeg],
    filter: &ToolFilter,
) -> Vec<(String, ApiToolMeta)> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for leg in legs {
        if !filter.allows_channel(&leg.channel) {
            continue;
        }
        for t in &leg.tools {
            if t.admin && !filter.include_admin {
                continue;
            }
            if !filter.allows_tool(&t.name) {
                continue;
            }
            // 同名跨频道：保留先扫到的（MCP tools/list 名必须唯一）
            if !seen.insert(t.name.clone()) {
                continue;
            }
            out.push((leg.channel.clone(), t.clone()));
        }
    }
    out
}

/// 把声明参数变成 MCP `inputSchema`（JSON Schema object）。
pub fn tool_input_schema(tool: &ApiToolMeta) -> Value {
    let mut properties = serde_json::Map::new();
    let mut required = Vec::new();
    for (key, p) in &tool.params {
        let mut prop = serde_json::Map::new();
        let ty = match p.type_name.as_deref() {
            Some("int") | Some("integer") => "integer",
            Some("bool") | Some("boolean") => "boolean",
            Some("number") | Some("float") => "number",
            _ => "string",
        };
        prop.insert("type".into(), Value::String(ty.into()));
        if let Some(ref d) = p.description {
            prop.insert("description".into(), Value::String(d.clone()));
        }
        if let Some(ref def) = p.default {
            prop.insert("default".into(), def.clone());
        }
        properties.insert(key.clone(), Value::Object(prop));
        if p.required {
            required.push(key.clone());
        }
    }
    // 统一可选 account，即便声明里已有也覆盖同名
    if !properties.contains_key("account") {
        properties.insert(
            "account".into(),
            serde_json::json!({
                "type": "string",
                "description": "目标账户（appid 或昵称）；缺省=频道默认号"
            }),
        );
    }
    let mut schema = serde_json::Map::new();
    schema.insert("type".into(), Value::String("object".into()));
    schema.insert("properties".into(), Value::Object(properties));
    if !required.is_empty() {
        required.sort();
        schema.insert("required".into(), Value::Array(required.into_iter().map(Value::String).collect()));
    }
    Value::Object(schema)
}

#[cfg(test)]
pub(crate) fn env_test_lock() -> std::sync::MutexGuard<'static, ()> {
    use std::sync::{Mutex, OnceLock};
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_weixin_fixture_and_filters_admin() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/acp/adapter/testdata/api-leg.toml");
        let leg = load_leg(&path, "weixin-oa").expect("load fixture");
        let names: Vec<_> = leg.tools.iter().map(|t| t.name.as_str()).collect();
        assert!(names.contains(&"weixin_mp_token"));
        assert!(names.contains(&"weixin_mp_draft_add"));
        assert!(names.contains(&"weixin_mp_freepublish_submit"));

        let visible = engine_visible_tools(&[leg]);
        let vnames: Vec<_> = visible.iter().map(|(_, t)| t.name.as_str()).collect();
        assert!(vnames.contains(&"weixin_mp_token"));
        assert!(vnames.contains(&"weixin_mp_draft_add"));
        assert!(
            !vnames.contains(&"weixin_mp_freepublish_submit"),
            "admin tool must not be injected for engine"
        );
    }

    #[test]
    fn scan_legs_from_channels_root_env() {
        let tmp = tempfile::tempdir().unwrap();
        let ch = tmp.path().join("weixin-oa/leg");
        std::fs::create_dir_all(&ch).unwrap();
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/acp/adapter/testdata/api-leg.toml"),
            ch.join("api-leg.toml"),
        )
        .unwrap();
        let legs = scan_legs_at(tmp.path(), None).expect("scan");
        assert_eq!(legs.len(), 1);
        assert_eq!(legs[0].channel, "weixin-oa");
        let visible = engine_visible_tools(&legs);
        assert!(visible.iter().any(|(_, t)| t.name == "weixin_mp_draft_add"));
    }

    #[test]
    fn tool_filter_by_tools_allowlist_hides_token() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/acp/adapter/testdata/api-leg.toml");
        let leg = load_leg(&path, "weixin-oa").unwrap();
        let filter = ToolFilter {
            channels: None,
            tools: Some(vec!["weixin_mp_draft_add".into()]),
            include_admin: false,
        };
        let names: Vec<_> = engine_visible_tools_filtered(&[leg], &filter)
            .into_iter()
            .map(|(_, t)| t.name)
            .collect();
        assert_eq!(names, vec!["weixin_mp_draft_add".to_string()]);
        assert!(!names.iter().any(|n| n == "weixin_mp_token"));
        assert!(!names.iter().any(|n| n == "weixin_mp_freepublish_submit"));
    }

    #[test]
    fn tool_filter_by_channel_drops_other_legs() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/acp/adapter/testdata/api-leg.toml");
        let weixin = load_leg(&path, "weixin-oa").unwrap();
        let other = ApiLeg {
            channel: "other-oa".into(),
            path: path.to_path_buf(),
            tools: weixin.tools.clone(),
        };
        let filter = ToolFilter {
            channels: Some(vec!["weixin-oa".into()]),
            tools: None,
            include_admin: false,
        };
        let vis = engine_visible_tools_filtered(&[weixin, other], &filter);
        assert!(vis.iter().all(|(c, _)| c == "weixin-oa"));
        assert!(vis.iter().any(|(_, t)| t.name == "weixin_mp_token"));
    }

    #[test]
    fn workspace_agent_toml_deps_drive_filter() {
        let _g = super::env_test_lock();
        std::env::remove_var("AGINX_API_LEG_TOOLS");
        std::env::remove_var("AGINX_API_LEG_CHANNELS");
        std::env::remove_var("AGINX_API_LEG_INCLUDE_ADMIN");
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path();
        std::fs::write(
            ws.join("agent.toml"),
            r#"
name = "ai-writer"
[dependencies]
api_legs = ["/home/channels/weixin-oa/leg/api-leg.toml"]
api_tools = ["weixin_mp_token", "weixin_mp_draft_add"]
"#,
        )
        .unwrap();
        let f = ToolFilter::resolve(Some(ws));
        assert_eq!(f.channels.as_ref().unwrap(), &vec!["weixin-oa".to_string()]);
        assert_eq!(
            f.tools.as_ref().unwrap(),
            &vec![
                "weixin_mp_token".to_string(),
                "weixin_mp_draft_add".to_string()
            ]
        );
        // freepublish listed in some templates still admin-gated unless include_admin
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/acp/adapter/testdata/api-leg.toml");
        let leg = load_leg(&path, "weixin-oa").unwrap();
        let names: Vec<_> = engine_visible_tools_filtered(&[leg], &f)
            .into_iter()
            .map(|(_, t)| t.name)
            .collect();
        assert!(names.contains(&"weixin_mp_token".to_string()), "{names:?}");
        assert!(names.contains(&"weixin_mp_draft_add".to_string()), "{names:?}");
        assert!(!names.contains(&"weixin_mp_freepublish_submit".to_string()), "{names:?}");
        // clear for siblings
        std::env::remove_var("AGINX_API_LEG_TOOLS");
        std::env::remove_var("AGINX_API_LEG_CHANNELS");
    }

    #[test]
    fn env_tools_override_workspace() {
        let _g = super::env_test_lock();
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("agent.toml"),
            r#"
[dependencies]
api_tools = ["weixin_mp_token", "weixin_mp_draft_add"]
"#,
        )
        .unwrap();
        std::env::remove_var("AGINX_API_LEG_CHANNELS");
        std::env::set_var("AGINX_API_LEG_TOOLS", "weixin_mp_draft_add");
        let f = ToolFilter::resolve(Some(tmp.path()));
        std::env::remove_var("AGINX_API_LEG_TOOLS");
        assert_eq!(f.tools.as_ref().unwrap(), &vec!["weixin_mp_draft_add".to_string()]);
    }
}
