//! Shared declarative `/home/ui/` loader with Safe Fallback (SHELL.md §3.2 & §4).
//!
//! Consumed by both Terminal Shell and Phone Shell so Agent-generated UI
//! customizations (`theme.toml`, `actions.toml`, `widgets/*.toml`) work
//! consistently across hardware and can NEVER brick the shell.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeConfig {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default = "default_greeting")]
    pub greeting: String,
    #[serde(default = "default_persona_label")]
    pub persona_label: String,
}

fn default_mode() -> String {
    "dark".to_string()
}
fn default_accent() -> String {
    "#38bdf8".to_string()
}
fn default_title() -> String {
    "baize · 白泽".to_string()
}
fn default_greeting() -> String {
    "你好，随时可以说话或输入指令。".to_string()
}
fn default_persona_label() -> String {
    "白泽".to_string()
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            accent: default_accent(),
            title: default_title(),
            greeting: default_greeting(),
            persona_label: default_persona_label(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuickAction {
    pub key: String,
    pub label: String,
    pub prompt: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ActionsFile {
    #[serde(default)]
    action: Vec<QuickAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WidgetCard {
    #[serde(default)]
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct UiConfig {
    pub theme: ThemeConfig,
    pub actions: Vec<QuickAction>,
    pub widgets: Vec<WidgetCard>,
    /// True if any file under `/home/ui/` was malformed and fell back to safe defaults.
    pub fell_back: bool,
    pub warnings: Vec<String>,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            theme: ThemeConfig::default(),
            actions: Vec::new(),
            widgets: Vec::new(),
            fell_back: false,
            warnings: Vec::new(),
        }
    }
}

impl UiConfig {
    /// Load `/home/ui/{theme.toml, actions.toml, widgets/*.toml}`.
    /// Never fails: malformed files record a warning and fall back safely.
    pub fn load(home_dir: &Path) -> Self {
        let ui_dir = home_dir.join("ui");
        if !ui_dir.is_dir() {
            return Self::default();
        }

        let mut cfg = Self::default();

        // 1. theme.toml
        let theme_path = ui_dir.join("theme.toml");
        if theme_path.is_file() {
            match fs::read_to_string(&theme_path)
                .ok()
                .and_then(|s| toml::from_str::<ThemeConfig>(&s).ok())
            {
                Some(t) => cfg.theme = t,
                None => {
                    cfg.fell_back = true;
                    cfg.warnings
                        .push("theme.toml 解析失败，已回退内置安全默认主题".to_string());
                }
            }
        }

        // 2. actions.toml
        let actions_path = ui_dir.join("actions.toml");
        if actions_path.is_file() {
            match fs::read_to_string(&actions_path)
                .ok()
                .and_then(|s| toml::from_str::<ActionsFile>(&s).ok())
            {
                Some(af) => cfg.actions = af.action,
                None => {
                    cfg.fell_back = true;
                    cfg.warnings
                        .push("actions.toml 解析失败，已跳过自定义快捷动作".to_string());
                }
            }
        }

        // 3. widgets/*.toml
        let widgets_dir = ui_dir.join("widgets");
        if widgets_dir.is_dir() {
            if let Ok(entries) = fs::read_dir(&widgets_dir) {
                let mut paths: Vec<_> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("toml"))
                    .collect();
                paths.sort();

                for p in paths {
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("widget")
                        .to_string();
                    match fs::read_to_string(&p)
                        .ok()
                        .and_then(|s| toml::from_str::<WidgetCard>(&s).ok())
                    {
                        Some(mut w) => {
                            if w.id.is_empty() {
                                w.id = stem;
                            }
                            cfg.widgets.push(w);
                        }
                        None => {
                            cfg.fell_back = true;
                            cfg.warnings
                                .push(format!("widgets/{stem}.toml 解析失败，已忽略"));
                        }
                    }
                }
            }
        }

        cfg
    }

    /// Find a custom quick action by key (case-insensitive, with or without leading `/`).
    pub fn find_action(&self, key: &str) -> Option<&QuickAction> {
        let needle = key.trim_start_matches('/');
        self.actions
            .iter()
            .find(|a| a.key.eq_ignore_ascii_case(needle))
    }

    /// Convert hex accent (`#RRGGBB`) to ANSI 24-bit foreground escape code, falling back to cyan.
    pub fn ansi_accent(&self) -> String {
        if let Some(hex) = self.theme.accent.strip_prefix('#') {
            if hex.len() == 6 {
                if let (Ok(r), Ok(g), Ok(b)) = (
                    u8::from_str_radix(&hex[0..2], 16),
                    u8::from_str_radix(&hex[2..4], 16),
                    u8::from_str_radix(&hex[4..6], 16),
                ) {
                    return format!("\x1b[38;2;{r};{g};{b}m");
                }
            }
        }
        "\x1b[36m".to_string()
    }
}
