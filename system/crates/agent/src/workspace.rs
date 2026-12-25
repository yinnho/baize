//! `/home` & `/home/workflows/<id>/` persona and policy assembly.

use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct AgentPolicy {
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub allow_bash: Option<bool>,
    #[serde(default = "default_max_steps")]
    pub max_steps: usize,
    #[serde(default = "default_compact_trigger_bytes")]
    pub compact_trigger_bytes: usize,
    #[serde(default = "default_retain_turns")]
    pub retain_turns: usize,
    /// Optional D17 allowlist of channel leg names (empty = all legs allowed).
    #[serde(default)]
    pub api_legs: Vec<String>,
    /// Optional D17 allowlist of tool names (empty = all non-admin tools allowed).
    #[serde(default)]
    pub api_tools: Vec<String>,
}

fn default_max_steps() -> usize {
    16
}

fn default_compact_trigger_bytes() -> usize {
    48 * 1024
}

fn default_retain_turns() -> usize {
    6
}

impl Default for AgentPolicy {
    fn default() -> Self {
        Self {
            model: None,
            allow_bash: None,
            max_steps: default_max_steps(),
            compact_trigger_bytes: default_compact_trigger_bytes(),
            retain_turns: default_retain_turns(),
            api_legs: Vec::new(),
            api_tools: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Workspace {
    pub home_dir: PathBuf,
    pub agent_id: String,
    pub workspace_root: PathBuf,
    pub policy: AgentPolicy,
    pub system_prompt: String,
}

impl Workspace {
    pub fn load(home_dir: &Path, agent_id: &str) -> Self {
        let workspace_root = if agent_id == "system" {
            home_dir.to_path_buf()
        } else {
            let wf = home_dir.join("workflows").join(agent_id);
            if wf.is_dir() {
                wf
            } else {
                home_dir.to_path_buf()
            }
        };

        let policy = load_policy(&workspace_root).unwrap_or_default();
        let system_prompt = assemble_system_prompt(home_dir, &workspace_root, agent_id);

        Self {
            home_dir: home_dir.to_path_buf(),
            agent_id: agent_id.to_string(),
            workspace_root,
            policy,
            system_prompt,
        }
    }

    pub fn allow_bash(&self) -> bool {
        self.policy
            .allow_bash
            .unwrap_or(self.agent_id == "system")
    }
}

fn load_policy(dir: &Path) -> Option<AgentPolicy> {
    let p = dir.join("policy.toml");
    let text = std::fs::read_to_string(p).ok()?;
    toml::from_str(&text).ok()
}

fn read_capped(path: &Path, max_bytes: usize) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.len() <= max_bytes {
        return Some(trimmed.to_string());
    }
    let mut end = max_bytes;
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    Some(format!("{}\n...[truncated]", &trimmed[..end]))
}

fn assemble_system_prompt(home_dir: &Path, workspace_root: &Path, agent_id: &str) -> String {
    let mut parts = Vec::new();

    if let Some(agents_md) = read_capped(&workspace_root.join("AGENTS.md"), 16 * 1024) {
        parts.push(agents_md);
    } else if workspace_root != home_dir {
        if let Some(root_md) = read_capped(&home_dir.join("AGENTS.md"), 16 * 1024) {
            parts.push(root_md);
        }
    } else {
        parts.push(format!(
            "You are baize ({agent_id}), the native personal agent running on this device."
        ));
    }

    if let Some(mem) = read_capped(&home_dir.join("MEMORY.md"), 12 * 1024) {
        parts.push(format!("## MEMORY INDEX\n\n{mem}"));
    }

    if let Some(wfs) = read_capped(&home_dir.join("workflows.md"), 8 * 1024) {
        parts.push(format!("## WORKFLOWS\n\n{wfs}"));
    }

    // Include hardware shell mode if a device profile is available on this host/device.
    if let Ok(dev) = hwd::from_path(&hwd::default_path()) {
        let caps = dev.capabilities();
        parts.push(format!(
            "## HARDWARE PROFILE\n\ndevice={} shell={} display={} touch={} audio={} camera={}",
            dev.device.name,
            caps.shell_mode.as_str(),
            caps.has_display,
            caps.has_touch,
            caps.has_audio,
            caps.has_camera
        ));
    }

    parts.join("\n\n---\n\n")
}
