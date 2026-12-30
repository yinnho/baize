//! 刀C：粘性分配表 routes.toml
//!
//! 派单优先级：`显式 agent > 粘性表[task_class] > default_agent`。
//! 先 ops 手改；信号喂研究线 verify/产物口径验收。

use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Routes {
    #[serde(default)]
    pub sticky: HashMap<String, String>,
    #[serde(default)]
    pub default_agent: Option<String>,
}

impl Routes {
    /// 显式 agent（非空）> sticky[task_class] > default_agent > fallback
    pub fn resolve(
        &self,
        explicit_agent: Option<&str>,
        task_class: Option<&str>,
        fallback: &str,
    ) -> String {
        if let Some(a) = explicit_agent.map(str::trim).filter(|s| !s.is_empty()) {
            return a.to_string();
        }
        if let Some(tc) = task_class.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(a) = self.sticky.get(tc) {
                if !a.is_empty() {
                    return a.clone();
                }
            }
        }
        self.default_agent
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| fallback.to_string())
    }
}

pub fn routes_path() -> PathBuf {
    crate::config::data_dir().join("routes.toml")
}

pub fn load() -> Routes {
    load_from_path(&routes_path())
}

pub fn load_from_path(path: &std::path::Path) -> Routes {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Routes::default();
    };
    match toml::from_str::<Routes>(&raw) {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "routes.toml parse failed");
            Routes::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn priority_explicit_over_sticky_over_default() {
        let mut sticky = HashMap::new();
        sticky.insert("晨报".into(), "claude".into());
        let r = Routes {
            sticky,
            default_agent: Some("grok".into()),
        };
        assert_eq!(r.resolve(Some("codex"), Some("晨报"), "x"), "codex");
        assert_eq!(r.resolve(None, Some("晨报"), "x"), "claude");
        assert_eq!(r.resolve(None, Some("未知"), "x"), "grok");
        assert_eq!(r.resolve(None, None, "x"), "grok");
    }

    #[test]
    fn parses_toml() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("routes.toml");
        let mut f = std::fs::File::create(&path).unwrap();
        writeln!(
            f,
            r#"
default_agent = "claude"

[sticky]
"晨报" = "claude"
"翻译" = "grok"
"#
        )
        .unwrap();
        let r = load_from_path(&path);
        assert_eq!(r.default_agent.as_deref(), Some("claude"));
        assert_eq!(r.sticky.get("翻译").map(String::as_str), Some("grok"));
    }
}
