//! `/home` & `/home/workflows/<id>/` persona and policy assembly.
//!
//! Implements Harness²'s `omitted-is-inherited` contract (D19):
//! child workflows only specify fields that differ from `/home/policy.toml`;
//! omitted fields inherit from root, and budget caps can only tighten.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use crate::experience::ExperienceStore;
use serde::{Deserialize, Serialize};

/// Partial TOML representation for `omitted-is-inherited` layering.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawAgentPolicy {
    pub model: Option<String>,
    /// Fast model tier used for short conversational / quick utility turns (default `"fast"`).
    pub fast_model: Option<String>,
    /// Enable automatic `fast` vs flagship (`opus`) dual-tier routing when `model` is not pinned.
    pub auto_fast_route: Option<bool>,
    pub synth_model: Option<String>,
    pub judge_model: Option<String>,
    pub meta_model: Option<String>,
    pub allow_bash: Option<bool>,
    pub max_steps: Option<usize>,
    pub compact_trigger_bytes: Option<usize>,
    pub retain_turns: Option<usize>,
    pub api_legs: Option<Vec<String>>,
    pub api_tools: Option<Vec<String>>,
    /// Protected budget key: max daily autonomous research turns.
    pub daily_research_budget: Option<u64>,
    /// Protected budget key: max daily adopted harness evolutions (aginx-research rate limit).
    pub daily_evolve_accept_limit: Option<u32>,
}

/// Fully resolved policy for an agent/workflow.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AgentPolicy {
    pub model: Option<String>,
    pub fast_model: String,
    pub auto_fast_route: bool,
    /// Model tag used by foreground/research synth execution.
    pub synth_model: String,
    /// Model tag used by independent evaluator (MUST differ from `synth_model`).
    pub judge_model: String,
    /// Model tag used by evolution meta-proposer.
    pub meta_model: String,
    pub allow_bash: Option<bool>,
    pub max_steps: usize,
    pub compact_trigger_bytes: usize,
    pub retain_turns: usize,
    /// Optional D17 allowlist of channel leg names (empty = all legs allowed).
    pub api_legs: Vec<String>,
    /// Optional D17 allowlist of tool names (empty = all non-admin tools allowed).
    pub api_tools: Vec<String>,
    pub daily_research_budget: u64,
    pub daily_evolve_accept_limit: u32,
}

impl Default for AgentPolicy {
    fn default() -> Self {
        Self {
            model: None,
            fast_model: "fast".to_string(),
            auto_fast_route: true,
            synth_model: "sonnet".to_string(),
            judge_model: "opus".to_string(),
            meta_model: "opus".to_string(),
            allow_bash: None,
            max_steps: 24,
            compact_trigger_bytes: 48 * 1024,
            retain_turns: 6,
            api_legs: Vec::new(),
            api_tools: Vec::new(),
            daily_research_budget: 20,
            daily_evolve_accept_limit: 2,
        }
    }
}

impl AgentPolicy {
    /// Merge root `/home/policy.toml` with optional child `workflows/<id>/policy.toml`
    /// using `omitted-is-inherited`. Child budgets are strictly clamped to `<= root`.
    pub fn resolve(root: Option<&RawAgentPolicy>, child: Option<&RawAgentPolicy>) -> Self {
        let mut p = Self::default();
        if let Some(r) = root {
            if r.model.is_some() {
                p.model = r.model.clone();
            }
            if let Some(v) = &r.fast_model {
                p.fast_model = v.clone();
            }
            if let Some(v) = r.auto_fast_route {
                p.auto_fast_route = v;
            }
            if let Some(v) = &r.synth_model {
                p.synth_model = v.clone();
            }
            if let Some(v) = &r.judge_model {
                p.judge_model = v.clone();
            }
            if let Some(v) = &r.meta_model {
                p.meta_model = v.clone();
            }
            if r.allow_bash.is_some() {
                p.allow_bash = r.allow_bash;
            }
            if let Some(v) = r.max_steps {
                p.max_steps = v;
            }
            if let Some(v) = r.compact_trigger_bytes {
                p.compact_trigger_bytes = v;
            }
            if let Some(v) = r.retain_turns {
                p.retain_turns = v;
            }
            if let Some(v) = &r.api_legs {
                p.api_legs = v.clone();
            }
            if let Some(v) = &r.api_tools {
                p.api_tools = v.clone();
            }
            if let Some(v) = r.daily_research_budget {
                p.daily_research_budget = v;
            }
            if let Some(v) = r.daily_evolve_accept_limit {
                p.daily_evolve_accept_limit = v;
            }
        }

        if let Some(c) = child {
            if c.model.is_some() {
                p.model = c.model.clone();
            }
            if let Some(v) = &c.fast_model {
                p.fast_model = v.clone();
            }
            if let Some(v) = c.auto_fast_route {
                p.auto_fast_route = v;
            }
            if let Some(v) = &c.synth_model {
                p.synth_model = v.clone();
            }
            if let Some(v) = &c.judge_model {
                p.judge_model = v.clone();
            }
            if let Some(v) = &c.meta_model {
                p.meta_model = v.clone();
            }
            // Note: allow_bash is NOT blindly inherited as true by child workflows unless explicit.
            p.allow_bash = c.allow_bash;
            if let Some(v) = c.max_steps {
                p.max_steps = v;
            }
            if let Some(v) = c.compact_trigger_bytes {
                p.compact_trigger_bytes = v;
            }
            if let Some(v) = c.retain_turns {
                p.retain_turns = v;
            }
            if let Some(v) = &c.api_legs {
                p.api_legs = v.clone();
            }
            if let Some(v) = &c.api_tools {
                p.api_tools = v.clone();
            }
            // Hard invariant: child policies may tighten budgets, never enlarge them beyond root.
            if let Some(v) = c.daily_research_budget {
                p.daily_research_budget = p.daily_research_budget.min(v);
            }
            if let Some(v) = c.daily_evolve_accept_limit {
                p.daily_evolve_accept_limit = p.daily_evolve_accept_limit.min(v);
            }
        }
        p
    }

    /// Constitutional invariant (D19 / aginx-research): evaluator model tag MUST differ from synth.
    pub fn validate_judge_separation(&self) -> Result<()> {
        let synth = self.synth_model.trim();
        let judge = self.judge_model.trim();
        if synth.is_empty() || judge.is_empty() {
            bail!("PolicyError: synth_model and judge_model must be non-empty");
        }
        if synth.eq_ignore_ascii_case(judge) {
            bail!(
                "PolicyError: judge_model ('{judge}') must differ from synth_model ('{synth}') (judge != synth invariant)"
            );
        }
        Ok(())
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
        let root_raw = load_raw_policy(home_dir);
        let (workspace_root, child_raw) = if agent_id == "system" {
            (home_dir.to_path_buf(), None)
        } else {
            let wf = home_dir.join("workflows").join(agent_id);
            if wf.is_dir() {
                let cr = load_raw_policy(&wf);
                (wf, cr)
            } else {
                (home_dir.to_path_buf(), None)
            }
        };

        let policy = if agent_id == "system" {
            AgentPolicy::resolve(root_raw.as_ref(), None)
        } else {
            // For non-system agents without their own policy.toml, still pass empty child
            // so allow_bash defaults to false rather than inheriting system's true.
            let empty = RawAgentPolicy::default();
            AgentPolicy::resolve(root_raw.as_ref(), Some(child_raw.as_ref().unwrap_or(&empty)))
        };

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

fn load_raw_policy(dir: &Path) -> Option<RawAgentPolicy> {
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

    if let Some(exp) = ExperienceStore::format_for_prompt(home_dir, agent_id) {
        parts.push(format!("## EXPERIENCE LESSONS\n\n{exp}"));
    }

    if agent_id == "system" {
        let taste_and_kb = crate::pulse::load_owner_taste_notes(home_dir);
        if !taste_and_kb.is_empty() {
            parts.push(format!("## CORE PROJECTS & OWNER TASTE\n\n{taste_and_kb}"));
        }
        if let Some(pulse_card) = crate::pulse::format_active_pulse_for_prompt(home_dir) {
            parts.push(format!("## ACTIVE WECHAT PULSE CARD\n\n{pulse_card}"));
        }
    }

    // Include hardware shell mode if a device profile is available on this host/device.
    if let Ok(dev) = hwd::from_path(&hwd::default_path()) {
        let caps = dev.capabilities();
        parts.push(format!(
            "## HARDWARE PROFILE\n\ndevice={} shell={} profile={} display={} touch={} audio={} camera={}",
            dev.device.name,
            caps.shell_mode.as_str(),
            caps.shell_mode.profile_name(),
            caps.has_display,
            caps.has_touch,
            caps.has_audio,
            caps.has_camera
        ));
        if caps.shell_mode == hwd::ShellMode::Phone {
            parts.push(
                "## PHONE UI COMPOSER (/home/ui/ — 千人千面声明式重构)\n\n\
你可以通过 `ui_write` 实时重构手机整屏布局与视觉风格（保存即热重载）：\n\
- `theme.toml`：`mode = \"dark\"|\"light\"`, `accent = \"#hex\"`, `accent2 = \"#hex\"`, `style = \"aurora\"|\"cyber\"|\"zen\"`, `font_scale = 0.8..1.65`（全局字号倍率，默认 1.0；用户说「字调大一点」直接设 `1.25`～`1.5`！）, `title`, `greeting`, `persona_label`\n\
- `layout.toml`：通过有序 `[[block]]` 自由增删/重组整张屏幕结构（顶层支持 `style = \"aurora\"|\"cyber\"|\"zen\"` 与 `font_scale = 0.8..1.65`），支持 10 种原生积木：\n\
  1. `status_bar` (`variant = \"pill\"|\"minimal\"|\"hidden\"`)\n\
  2. `clock_hero` (`size = \"md\"|\"lg\"`, `subtext`)\n\
  3. `beast_orb` (`size = \"compact\"|\"sm\"|\"md\"|\"lg\"`, `ring = \"orbit\"|\"minimal\"|\"none\"`, `show_greeting = true|false`)\n\
  4. `metric_row` (`cols = 1..4`, `items = [{ source = \"battery\"|\"memory\"|\"turns\"|\"uptime\"|\"model\"|\"net\"|\"custom\", label, value, sub, bar = true|false }]`)\n\
  5. `chat_feed` (`title`, `flex = 1`, `max_messages = 6` — 主屏常驻多轮对话气泡流)\n\
  6. `widgets` (`cols = 1|2` — 渲染 `widgets/*.toml`)\n\
  7. `quote` (`title`, `text` — 大字专注格言/焦点卡)\n\
  8. `action_grid` (`cols = 1|2|3`, `size = \"compact\"|\"normal\"|\"large\"` — 渲染 `actions.toml`，可做 2×2 超大字按钮)\n\
  9. `voice_bar` (`variant = \"bar\"|\"orb\"|\"compact\"`)\n\
  10. `spacer` (`flex = 1`)\n\
- `actions.toml`：`[[action]]` 含 `key`, `label`, `prompt`，可选 `app = \"<id>\"` 启动 `/home/ui/apps/<id>/index.html`（经 diting UI 引擎沙箱渲染）。\n\
- `voice.toml`：免手触语音唤醒配置（1 秒热重载，无需重启）：\n\
  - `mode = \"wake\"|\"ptt\"`（默认 `\"wake\"` 免手触语音唤醒；`\"ptt\"` 仅按住说话）\n\
  - `wake_words = [\"白泽\"]`（可随时改成主人喜欢的任意唤醒名，如 `[\"小星\"]`）\n\
  - `wake_aliases = [\"百择\", \"白则\", ...]`（改名时请顺手填入 3~6 个常见中文同音近音字，大幅提升离线语音唤醒率！）\n\
  - `awake_window_secs = 10`（单喊唤醒词后的免唤醒聆听秒数，3..60）、`followup_window_secs = 0`（回复播报完后是否自动延续聆听秒数）、`auto_speak = true|false`\n\
  - `asr_provider = \"auto\"|\"siliconflow\"|\"groq\"|\"openai\"|\"local\"`（默认 `\"auto\"`：检测 `/etc/aginx/env` 中的免费 `SILICONFLOW_API_KEY` 或 `GROQ_API_KEY` 自动走免费云端语音识别，无网/无 Key 自动无缝回退本地；**严禁**把任何 API Key 写进 `voice.toml`）\n\\n\
  - 当主人说「以后叫你 XX」「把唤醒词改成 XX」「给你改名叫 XX」时，请同时用 `ui_write` 更新 `voice.toml`（写入新 `wake_words` 与同音 `wake_aliases`）和 `theme.toml` 的 `persona_label` / `title`（保留原有 `style`/`accent`/`font_scale`）。\n\
- `home/index.html` 或 `apps/<id>/index.html`：面向 diting 引擎（`/run/diting-ui.sock` 已就绪）的离线 HTML+CSS+JS 自由整屏或交互微应用（如数独、2048、游戏厅）：\n\
  - 调用 `ui_write` 写入 `apps/<id>/index.html` 时，系统会自动跑 `diting ui-check --sandbox` 机检，通过后**自动弹出上屏**并自动收入主屏按钮区（无需手动改 `actions.toml`）；若 `ui-check` 报错会自动回滚并返回错误细节，请立刻修复后再写！\n\
  - 要打开已有微应用或原生终端应用，或从应用退回主屏，直接 `ui_write` 写入 `.open_app`：`{\"app\":\"sudoku\"}`、`{\"app\":\"claude\"}` 或 `{\"close\":true}`，无需重写 HTML。\n\
  - **安装外部原生软件（ARM64-musl CLI/TUI 应用，如 Claude Code / Grok / Codex / 任意 musl 二进制）**：\n\
    1. 先用 `bash` 检查 `/var/bin/` 与 `/home/apps/bin/` 是否已有对应可执行文件（例如 `/var/bin/claude`、`/var/bin/grok`、`/var/bin/codex`）。\n\
    2. 若本机尚无该软件：下载或解压其 **`aarch64-unknown-linux-musl`** 静态二进制到 `/home/apps/bin/<bin>` 并 `chmod 755` 验证可运行（切勿下载 glibc/x86_64 版本）。\n\
    3. 用 `ui_write` 写入 `apps/<id>/app.json`，例如：`{\"name\":\"Claude Code\",\"kind\":\"tui\",\"exec\":[\"/var/bin/claude\"],\"cwd\":\"/home\",\"icon\":\"claude\"}`（若二进制是你新安装到 `/home/apps/bin/<bin>` 的，再附带 `\"managed_bin\":\"/home/apps/bin/<bin>\"` 以便主人长按卸载时一并清理；系统内置 `/var/bin/` 勿填 `managed_bin`）。\n\
    4. 写完即刻在左滑应用桌面出现专属图标，点击直接弹出全屏交互终端与中文系统键盘，左上角 `< 返回` 回到桌面！\n\
  - **真机渲染注意**：精简 Linux 手机缺系统 Emoji 字库，界面图标请使用**内联 `<svg>`** 或纯中文/ASCII，**不要依赖 Emoji**；动态/实时小游戏（如赛车、贪吃蛇、俄罗斯方块、打飞机）请优先使用**纯 DOM+CSS 纯色块对象池 + `setInterval(..., 60)`**（更新 `style.left/top`，每帧 JS `< 2ms`，脏矩形局刷快且零看门狗熔断），**切勿**创建高分辨率全屏软渲 `<canvas>` 配 `requestAnimationFrame`（易超 50ms JS 熔断预算而被安全退出）；若确需 `<canvas>`，请固定小尺寸 `<= 320×480` 且避免在首屏或点击回调里 `resize` 或交错读 `clientWidth` 与 `getContext('2d')`。\n\
  - **严禁**通过 `bash` 调用旧版 `http://127.0.0.1:8089/open` 或写入 `/run/diting/show.html`，旧面板会抢占 Phone Shell 屏幕导致黑屏。\n\n\
## LOCAL RUNTIME & VOICE STYLE\n\n\
- 本机为精简嵌入式 Linux（无 `curl`，busybox `awk`/`wget` 不可靠）；凡需 HTTP/天气/网页抓取或 JSON 处理，请直接调用 `/var/bin/python3`（标准库 `urllib.request` / `json`），一次直出不试错。\n\
- 手机语音来自离线中文 ASR（SenseVoice），偶尔有同音近音偏差（常见映射：白泽←百择/白则、界面←基面/镜面、字号←姿势/字耗、数独←速读/速度、禅意大时钟←禅艺大师中/禅一档时钟、晨报←城堡）。请按拼音与手机上下文自动纠偏理解（例如用户说「做一个速读/速度小游戏」大概率是要「数独游戏」），不死抠字面。\n\
- 手机语音对话的回复会由本地 TTS 自动朗读：请用自然口语回复，不要念出 `#hex` 色码或底层配置键名。".to_string(),
            );
        }
    }

    parts.join("\n\n---\n\n")
}
