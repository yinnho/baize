//! L3 Phone Shell v3 — Live Runtime & `aginx-agent` UDS Bridge (`SHELL.md`).
//!
//! Manages live `/home/ui/` hot-reload, voice dictation/wake handoff (`/run/aginx-voice`),
//! instant local voice fast-path commands, and background UDS streaming to `aginx-agent`.
//! Declarative pixel rendering lives in `safe_shell.rs`; config parsing lives in `ui_config.rs`.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use baize_common::{
    send_agent_prompt as common_send_agent_prompt,
    AgentStreamEvent as ShellStreamEvent,
};
pub use baize_common::DEFAULT_AGENT_SOCKET;
use serde_json::{json, Value};

pub use crate::safe_shell::*;
pub use crate::ui_config::*;

// ============================================================================
// Live Phone Shell Runtime & Synchronous UDS Client
// ============================================================================

#[derive(Debug, Default)]
struct LiveAgentState {
    busy: bool,
    active_action: Option<usize>,
    prompt_echo: Option<String>,
    live_line: Option<String>,
    reply_body: Option<String>,
    tool_status: Option<String>,
    queued_voice_prompt: Option<String>,
    ui_reload_pending: bool,
    chat_reload_pending: bool,
    dirty: bool,
}

const DEFAULT_VOICE_DIR: &str = "/run/aginx-voice";

/// Live Phone Shell runtime wired into `aginx-term`'s DRM event loop.
pub struct PhoneShellRuntime {
    pub home_dir: PathBuf,
    pub socket_path: PathBuf,
    pub net_warn_path: PathBuf,
    pub voice_dir: PathBuf,
    pub cfg: PhoneUiConfig,
    pub telemetry: DeviceTelemetry,
    pub chat_history: Vec<ChatMessage>,
    pub last_layout: Option<PhoneLayout>,
    pub voice_status: Option<VoiceLiveStatus>,
    shared: Arc<Mutex<LiveAgentState>>,
    last_fs_check: Instant,
    last_net_check: Instant,
    last_tel_check: Instant,
    last_voice_state_check: Option<Instant>,
    last_net_warn: Option<String>,
    voice_marker_at: Option<Instant>,
    recognizing_until: Option<Instant>,
    voice_notice_until: Option<Instant>,
    screen_wake_pending: bool,
}

impl PhoneShellRuntime {
    pub fn new(home_dir: PathBuf, socket_path: PathBuf) -> Self {
        Self::with_paths(
            home_dir,
            socket_path,
            PathBuf::from(WARN_NET_PATH),
            PathBuf::from(DEFAULT_VOICE_DIR),
        )
    }

    pub fn with_paths(
        home_dir: PathBuf,
        socket_path: PathBuf,
        net_warn_path: PathBuf,
        voice_dir: PathBuf,
    ) -> Self {
        let cfg = PhoneUiConfig::load(&home_dir);
        let telemetry = DeviceTelemetry::sample(&home_dir);
        let chat_history = load_recent_chat_history(&home_dir, 8);
        let last_net_warn = read_net_warning(&net_warn_path);
        Self {
            home_dir,
            socket_path,
            net_warn_path,
            voice_dir,
            cfg,
            telemetry,
            chat_history,
            last_layout: None,
            voice_status: None,
            shared: Arc::new(Mutex::new(LiveAgentState::default())),
            last_fs_check: Instant::now(),
            last_net_check: Instant::now(),
            last_tel_check: Instant::now(),
            last_voice_state_check: None,
            last_net_warn,
            voice_marker_at: None,
            recognizing_until: None,
            voice_notice_until: None,
            screen_wake_pending: false,
        }
    }

    /// True while voice wake/listening/recognizing/speaking is active so the
    /// bottom waveform stays animated smoothly.
    #[cfg(test)]
    pub fn is_voice_active(&self) -> bool {
        self.voice_status.as_ref().is_some_and(|s| {
            matches!(
                s.state.as_str(),
                "awake" | "listening" | "recognizing" | "speaking"
            )
        })
    }

    /// Consumes a one-shot screen-wake flag raised when hands-free wake word
    /// triggers or a voice utterance arrives while the OLED is blanked.
    pub fn take_screen_wake(&mut self) -> bool {
        std::mem::take(&mut self.screen_wake_pending)
    }

    pub fn is_active(&self) -> bool {
        if std::env::var("BAIZE_PHONE_UI").as_deref() == Ok("1") {
            return true;
        }
        self.home_dir.join("ui").is_dir() || self.socket_path.exists()
    }

    fn ensure_voice_marker(&mut self) {
        if !self.is_active() {
            return;
        }
        let due = self
            .voice_marker_at
            .map_or(true, |t| t.elapsed() >= Duration::from_secs(10));
        if due {
            self.voice_marker_at = Some(Instant::now());
            let marker = self.voice_dir.join("phone_ui");
            let _ = fs::create_dir_all(&self.voice_dir);
            let _ = fs::write(&marker, "1\n");
        }
    }

    pub fn show_notice(&mut self, msg: &str) {
        if let Ok(mut st) = self.shared.lock() {
            if !st.busy {
                st.live_line = Some(msg.to_string());
                st.dirty = true;
            }
        }
        self.voice_notice_until = Some(Instant::now() + Duration::from_secs(4));
    }

    /// Force reload `/home/ui/` configuration (e.g. after Web Desktop deletes or installs an app).
    pub fn reload_ui_config(&mut self) {
        self.cfg = PhoneUiConfig::load(&self.home_dir);
        self.telemetry = DeviceTelemetry::sample(&self.home_dir);
    }

    /// Dismiss any active reply overlay state (called from Web Desktop `window.baize.dismissReply()`).
    pub fn dismiss_reply(&mut self) {
        if let Ok(mut st) = self.shared.lock() {
            st.reply_body = None;
            st.prompt_echo = None;
            st.live_line = None;
            st.dirty = true;
        }
    }

    /// Live JSON telemetry + voice + reply snapshot pushed to fullscreen Web Desktop (`window.baize.sys()`).
    pub fn web_sys_snapshot(&self, time: &str, date: &str, boot_net_ok: bool) -> serde_json::Value {
        let net = live_net_ok(boot_net_ok, &self.net_warn_path);
        let (busy, prompt_echo, reply_body, live_line) = self
            .shared
            .lock()
            .map(|st| {
                (
                    st.busy,
                    st.prompt_echo.clone().unwrap_or_default(),
                    st.reply_body.clone().unwrap_or_default(),
                    st.live_line.clone().unwrap_or_default(),
                )
            })
            .unwrap_or_default();
        let persona_label = self
            .voice_status
            .as_ref()
            .map(|v| v.wake_word.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.cfg.theme.title.clone());
        let wake_word = persona_label.clone();
        let voice_state = self
            .voice_status
            .as_ref()
            .map(|v| v.state.as_str())
            .unwrap_or("standby");
        let voice_mode = self
            .voice_status
            .as_ref()
            .map(|v| v.mode.as_str())
            .unwrap_or("wake");
        serde_json::json!({
            "time": time,
            "date": date,
            "battery_pct": self.telemetry.battery_pct,
            "charging": self.telemetry.charging,
            "net": net,
            "knowledge_count": self.telemetry.knowledge_count,
            "today_turns": self.telemetry.today_turns,
            "model_tag": self.telemetry.model_tag,
            "persona_label": persona_label,
            "wake_word": wake_word,
            "voice_state": voice_state,
            "voice_mode": voice_mode,
            "busy": busy,
            "prompt_echo": prompt_echo,
            "reply_body": reply_body,
            "live_line": live_line,
        })
    }

    fn poll_voice_state(&mut self) -> bool {
        let due = self
            .last_voice_state_check
            .map_or(true, |t| t.elapsed() >= Duration::from_millis(120));
        if !due {
            return false;
        }
        self.last_voice_state_check = Some(Instant::now());
        let state_path = self.voice_dir.join("state");
        let parsed = fs::read_to_string(&state_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .map(|v| VoiceLiveStatus {
                mode: v
                    .get("mode")
                    .and_then(|s| s.as_str())
                    .unwrap_or("ptt")
                    .to_string(),
                state: v
                    .get("state")
                    .and_then(|s| s.as_str())
                    .unwrap_or("ptt")
                    .to_string(),
                wake_word: v
                    .get("wake_word")
                    .and_then(|s| s.as_str())
                    .unwrap_or("白泽")
                    .to_string(),
            });
        if parsed != self.voice_status {
            let became_awake = parsed
                .as_ref()
                .is_some_and(|s| matches!(s.state.as_str(), "awake" | "listening"));
            let was_awake = self
                .voice_status
                .as_ref()
                .is_some_and(|s| matches!(s.state.as_str(), "awake" | "listening"));
            if became_awake && !was_awake {
                self.screen_wake_pending = true;
            }
            self.voice_status = parsed;
            return true;
        }
        false
    }

    fn poll_voice_heard(&mut self) -> bool {
        let heard = self.voice_dir.join("heard");
        if !heard.exists() {
            return false;
        }
        let claimed = self.voice_dir.join("heard.reading");
        if fs::rename(&heard, &claimed).is_err() {
            return false;
        }
        let raw = fs::read_to_string(&claimed).ok();
        let _ = fs::remove_file(&claimed);
        let Some(raw) = raw else {
            return false;
        };
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            return false;
        };
        self.recognizing_until = None;
        if let Some(text) = v.get("text").and_then(|s| s.as_str()).map(str::trim) {
            if !text.is_empty() {
                self.voice_notice_until = None;
                self.screen_wake_pending = true;
                self.trigger_voice_prompt(text);
                return true;
            }
        }
        if let Some(err) = v.get("error").and_then(|s| s.as_str()).map(str::trim) {
            if !err.is_empty() {
                if let Ok(mut st) = self.shared.lock() {
                    if !st.busy {
                        st.live_line = Some(err.to_string());
                        st.dirty = true;
                    }
                }
                self.voice_notice_until = Some(Instant::now() + Duration::from_secs(3));
                return true;
            }
        }
        false
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        self.ensure_voice_marker();
        if self.poll_voice_state() {
            changed = true;
        }
        if self.poll_voice_heard() {
            changed = true;
        }
        // Drain 1-slot queued follow-up voice prompt once current agent turn completes
        let next_queued = self.shared.lock().ok().and_then(|mut st| {
            if !st.busy {
                st.queued_voice_prompt.take()
            } else {
                None
            }
        });
        if let Some(prompt) = next_queued {
            self.trigger_voice_prompt(&prompt);
            changed = true;
        }
        if let Some(until) = self.recognizing_until {
            if Instant::now() >= until {
                self.recognizing_until = None;
                if let Ok(mut st) = self.shared.lock() {
                    if !st.busy && st.live_line.as_deref() == Some("识别语音中…") {
                        st.live_line = Some("语音服务未响应，请重试".into());
                        st.dirty = true;
                    }
                }
                self.voice_notice_until = Some(Instant::now() + Duration::from_secs(3));
                changed = true;
            }
        }
        if let Some(until) = self.voice_notice_until {
            if Instant::now() >= until {
                self.voice_notice_until = None;
                if let Ok(mut st) = self.shared.lock() {
                    if !st.busy && st.reply_body.is_none() {
                        st.live_line = None;
                        st.dirty = true;
                    }
                }
                changed = true;
            }
        }
        let mut need_reload = false;
        let mut need_chat = false;
        if let Ok(mut st) = self.shared.lock() {
            if st.dirty {
                st.dirty = false;
                changed = true;
            }
            if st.ui_reload_pending {
                st.ui_reload_pending = false;
                need_reload = true;
            }
            if st.chat_reload_pending {
                st.chat_reload_pending = false;
                need_chat = true;
            }
        }
        if need_chat {
            self.chat_history = load_recent_chat_history(&self.home_dir, 8);
            changed = true;
        }
        if self.last_net_check.elapsed() >= Duration::from_secs(2) {
            self.last_net_check = Instant::now();
            let cur_warn = read_net_warning(&self.net_warn_path);
            if cur_warn != self.last_net_warn {
                self.last_net_warn = cur_warn;
                changed = true;
            }
        }
        if self.last_tel_check.elapsed() >= Duration::from_secs(10) {
            self.last_tel_check = Instant::now();
            let fresh_tel = DeviceTelemetry::sample(&self.home_dir);
            if fresh_tel.battery_pct != self.telemetry.battery_pct
                || fresh_tel.charging != self.telemetry.charging
                || fresh_tel.knowledge_count != self.telemetry.knowledge_count
                || fresh_tel.today_turns != self.telemetry.today_turns
                || fresh_tel.uptime_label != self.telemetry.uptime_label
            {
                self.telemetry = fresh_tel;
                changed = true;
            }
        }
        if need_reload || self.last_fs_check.elapsed() >= Duration::from_secs(3) {
            self.last_fs_check = Instant::now();
            let fresh = PhoneUiConfig::load(&self.home_dir);
            if fresh.theme != self.cfg.theme
                || fresh.layout != self.cfg.layout
                || fresh.actions != self.cfg.actions
                || fresh.widgets != self.cfg.widgets
                || fresh.fell_back != self.cfg.fell_back
            {
                self.cfg = fresh;
                changed = true;
            }
        }
        changed
    }

    /// True when the full-modal floating Reply Sheet is currently displayed above the home screen.
    pub fn is_reply_overlay_open(&self) -> bool {
        if self.cfg.layout.has_chat_feed() {
            return false;
        }
        self.shared
            .lock()
            .map(|st| st.reply_body.is_some())
            .unwrap_or(false)
    }

    pub fn hit_action(&self, x: usize, y: usize) -> Option<(usize, QuickAction)> {
        if self.is_reply_overlay_open() {
            return None;
        }
        let layout = self.last_layout.as_ref()?;
        for (i, r) in layout.action_rects.iter().enumerate() {
            if r.contains(x, y) {
                return self.cfg.actions.get(i).cloned().map(|a| (i, a));
            }
        }
        None
    }

    pub fn hit_widget_action(&self, x: usize, y: usize) -> Option<QuickAction> {
        if self.is_reply_overlay_open() {
            return None;
        }
        if let Ok(st) = self.shared.lock() {
            if st.busy {
                return None;
            }
        }
        let layout = self.last_layout.as_ref()?;
        for (i, r) in layout.widget_rects.iter().enumerate() {
            if r.contains(x, y) {
                if let Some(w) = self.cfg.widgets.get(i) {
                    let prompt = if !w.action_prompt.trim().is_empty() {
                        w.action_prompt.clone()
                    } else {
                        format!("请围绕「{}」给我一份简明最新进展", w.title)
                    };
                    return Some(QuickAction {
                        key: w.id.clone(),
                        label: w.title.clone(),
                        prompt,
                        app: String::new(),
                    });
                }
            }
        }
        None
    }

    /// Strict modal touch capture for the floating Reply Sheet.
    ///
    /// When the overlay is open, ALWAYS returns `true` so touches NEVER click through
    /// to underlying `action_grid`, `widgets`, or `voice_bar` buttons.
    /// - Tapping the `X 收起` pill (with generous thumb padding) always dismisses.
    /// - When idle (`!busy`), tapping anywhere (sheet or dimmed backdrop) dismisses.
    pub fn handle_reply_overlay_tap(&mut self, x: usize, y: usize) -> bool {
        if !self.is_reply_overlay_open() {
            return false;
        }
        let hit_dismiss = self.last_layout.as_ref().map_or(false, |l| {
            let pad = 28usize;
            let x0 = l.dismiss_pill.x.saturating_sub(pad);
            let y0 = l.dismiss_pill.y.saturating_sub(pad);
            x >= x0
                && x <= l.dismiss_pill.x + l.dismiss_pill.w + pad
                && y >= y0
                && y <= l.dismiss_pill.y + l.dismiss_pill.h + pad
        });
        if let Ok(mut st) = self.shared.lock() {
            if st.reply_body.is_some() && (hit_dismiss || !st.busy) {
                st.reply_body = None;
                st.prompt_echo = None;
                st.live_line = None;
                st.dirty = true;
            }
        }
        true
    }

    /// Hit-test the declarative bottom Voice Bar / Voice Orb with generous thumb padding.
    pub fn hit_voice_bar(&self, x: usize, y: usize) -> bool {
        let Some(r) = self.last_layout.as_ref().and_then(|l| l.voice_dock) else {
            return false;
        };
        let pad_x = 24usize;
        let pad_y = 20usize;
        let x0 = r.x.saturating_sub(pad_x);
        let y0 = r.y.saturating_sub(pad_y);
        x >= x0 && x <= r.x + r.w + pad_x && y >= y0 && y <= r.y + r.h + pad_y
    }

    pub fn on_voice_hold_start(&mut self) {
        self.recognizing_until = None;
        self.voice_notice_until = None;
        let _ = fs::remove_file(self.voice_dir.join("speak"));
        if let Ok(mut st) = self.shared.lock() {
            if !st.busy {
                st.live_line = Some("正在聆听，松开即可发送…".into());
                st.dirty = true;
            }
        }
    }

    pub fn on_voice_released(&mut self) {
        self.voice_notice_until = None;
        self.recognizing_until = Some(Instant::now() + Duration::from_secs(12));
        if let Ok(mut st) = self.shared.lock() {
            if !st.busy {
                st.live_line = Some("识别语音中…".into());
                st.dirty = true;
            }
        }
    }

    pub fn trigger_action(&mut self, idx: Option<usize>, act: &QuickAction) {
        self.trigger_prompt_inner(idx, &act.label, &act.prompt, false);
    }

    pub fn trigger_voice_prompt(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed == "取消排队" {
            if let Ok(mut st) = self.shared.lock() {
                st.queued_voice_prompt = None;
                st.live_line = Some("已取消排队指令".into());
                st.dirty = true;
            }
            return;
        }
        // 0-LLM 极速本地快车道（借鉴 dsh-skydive-win/instant.mjs）：纯本机可立即完成的
        // 独立短指令（字号/风格/明暗/时间/电量/朗读开关/打开或退出已有微应用）<20ms 直接生效，不走大模型。
        if let Some((reply, should_speak, show_sheet)) = self.try_instant_local_command_ex(trimmed) {
            if let Ok(mut st) = self.shared.lock() {
                st.prompt_echo = Some(trimmed.to_string());
                st.live_line = Some(reply.clone());
                if show_sheet && !self.cfg.layout.has_chat_feed() {
                    st.reply_body = Some(reply.clone());
                } else {
                    st.reply_body = None;
                }
                st.dirty = true;
            }
            self.voice_notice_until = Some(Instant::now() + Duration::from_secs(4));
            if should_speak {
                let _ = fs::create_dir_all(&self.voice_dir);
                let tmp = self.voice_dir.join("speak.tmp");
                let dst = self.voice_dir.join("speak");
                if fs::write(&tmp, reply.as_bytes()).is_ok() {
                    let _ = fs::rename(&tmp, &dst);
                }
            }
            return;
        }
        if let Ok(mut st) = self.shared.lock() {
            if st.busy {
                st.queued_voice_prompt = Some(trimmed.to_string());
                let preview: String = trimmed.chars().take(14).collect();
                st.live_line = Some(format!("已排队：{preview}"));
                st.dirty = true;
                return;
            }
        }
        let short: String = trimmed.chars().take(18).collect();
        let label = if trimmed.chars().count() > 18 {
            format!("「{short}…」")
        } else {
            format!("「{short}」")
        };
        self.trigger_prompt_inner(None, &label, trimmed, true);
    }

    /// 0-LLM 本地快车道：返回 `(reply, should_speak, show_reply_sheet)`。
    pub fn try_instant_local_command_ex(&mut self, raw: &str) -> Option<(String, bool, bool)> {
        let clean: String = raw
            .chars()
            .filter(|c| {
                !c.is_whitespace()
                    && !matches!(c, '，' | ',' | '。' | '.' | '！' | '!' | '？' | '?' | '、')
            })
            .collect();
        if clean.is_empty() || clean.chars().count() > 14 {
            return None;
        }

        // 0a. 极速退出当前微应用 / 恢复主屏（写 /home/ui/.open_app -> DitingHost::poll 毫秒级关闭）
        if matches!(
            clean.as_str(),
            "恢复主屏" | "回到主屏" | "回主屏" | "返回主屏" | "退出游戏" | "关闭游戏" | "退出微应用" | "退出应用"
        ) {
            self.write_open_app_signal(&json!({ "close": true }));
            return Some(("已回到主屏。".into(), true, false));
        }

        // 0b. 极速打开已安装微应用（如「打开数独」「玩数独」「打开极速飞车」「数独」；
        //     仅当明确是打开/玩/直接叫名且不含「做/写/改/加/删」创作动词时走 0-LLM 秒开）
        let is_create_or_edit = ["做", "写", "改", "换", "删", "去", "加", "造", "新"]
            .iter()
            .any(|k| clean.contains(k));
        if !is_create_or_edit {
            let target_name = clean
                .strip_prefix("打开")
                .or_else(|| clean.strip_prefix("玩一下"))
                .or_else(|| clean.strip_prefix("玩个"))
                .or_else(|| clean.strip_prefix("玩"))
                .or_else(|| clean.strip_prefix("启动"))
                .or_else(|| clean.strip_prefix("进入"))
                .unwrap_or(clean.as_str())
                .trim_end_matches("小游戏")
                .trim_end_matches("游戏");
            if !target_name.is_empty() && target_name.chars().count() >= 2 {
                let fresh = PhoneUiConfig::load(&self.home_dir);
                if let Some(act) = fresh.actions.iter().find(|a| {
                    !a.app.is_empty()
                        && (a.label == target_name
                            || a.app.eq_ignore_ascii_case(target_name)
                            || a.label.contains(target_name)
                            || target_name.contains(&a.label))
                }) {
                    let app_id = act.app.clone();
                    let label = act.label.clone();
                    self.cfg = fresh;
                    self.write_open_app_signal(&json!({ "app": app_id, "title": label }));
                    return Some((format!("正在打开{label}。"), true, false));
                }
            }
        }

        self.try_instant_local_command(raw)
            .map(|(msg, speak)| (msg, speak, true))
    }

    fn write_open_app_signal(&self, payload: &Value) {
        let ui_dir = self.home_dir.join("ui");
        let _ = fs::create_dir_all(&ui_dir);
        let tmp = ui_dir.join(".open_app.tmp");
        let dst = ui_dir.join(".open_app");
        if let Ok(s) = serde_json::to_string(payload) {
            if fs::write(&tmp, s.as_bytes()).is_ok() {
                let _ = fs::rename(&tmp, &dst);
            }
        }
    }

    /// 0-LLM 本地快车道：仅匹配独立短指令（≤14 字且不含多步连接词），直接修改
    /// `/home/ui/{theme,voice}.toml` 或读取本机实时状态并立刻热重载。
    pub fn try_instant_local_command(&mut self, raw: &str) -> Option<(String, bool)> {
        let clean: String = raw
            .chars()
            .filter(|c| {
                !c.is_whitespace()
                    && !matches!(c, '，' | ',' | '。' | '.' | '！' | '!' | '？' | '?' | '、')
            })
            .collect();
        if clean.is_empty() || clean.chars().count() > 14 {
            return None;
        }
        // 多步复合句一律交给大模型，绝不误截
        for multi in ["然后", "并且", "顺便", "接着", "再帮", "帮我写", "游戏", "晨报", "天气"] {
            if clean.contains(multi) {
                return None;
            }
        }

        // 1. 本地时间直报
        if matches!(
            clean.as_str(),
            "现在几点" | "现在几点了" | "几点了" | "几点" | "看下时间" | "看看时间" | "报时"
        ) {
            let tz = std::env::var("TZ")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| fs::read_to_string("/etc/TZ").ok().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "CST-8".to_string());
            let clk = crate::read_clock(&tz);
            let spoken = clk.time.replace(':', "点");
            return Some((format!("现在是 {spoken} 分（{}）。", clk.date), true));
        }

        // 2. 电量直报
        if matches!(
            clean.as_str(),
            "电量多少" | "还有多少电" | "电量" | "看看电量" | "看下电量" | "电池多少"
        ) {
            self.telemetry = DeviceTelemetry::sample(&self.home_dir);
            let msg = match self.telemetry.battery_pct {
                Some(pct) if self.telemetry.charging => format!("当前电量 {pct}%，正在充电。"),
                Some(pct) => format!("当前电量 {pct}%。"),
                None => "暂时读不到电池电量。".into(),
            };
            return Some((msg, true));
        }

        // 3. 全局字号秒调（font_scale）
        let is_font = clean.contains("字号") || clean.contains("字体") || clean.contains("字调");
        if is_font {
            let cur = self.cfg.effective_font_scale();
            let target = if clean.contains("恢复") || clean.contains("默认") || clean.contains("重置") {
                Some(1.0f32)
            } else if clean.contains("放大") || clean.contains("调大") || clean.contains("大一点") || clean.contains("变大") {
                Some((cur + 0.15).min(1.65))
            } else if clean.contains("缩小") || clean.contains("调小") || clean.contains("小一点") || clean.contains("变小") {
                Some((cur - 0.15).max(0.8))
            } else {
                None
            };
            if let Some(next_scale) = target {
                let rounded = (next_scale * 100.0).round() / 100.0;
                if self.patch_toml_kv("theme.toml", "font_scale", toml::Value::Float(rounded as f64)).is_ok() {
                    let _ = self.remove_toml_key("layout.toml", "font_scale");
                    self.cfg = PhoneUiConfig::load(&self.home_dir);
                    return Some((format!("已将全局字号调为 {:.2} 倍。", rounded), true));
                }
            }
        }

        // 4. 视觉风格 / 明暗模式秒切
        let style_hit = if clean.contains("禅意") {
            Some(("zen", "禅意"))
        } else if clean.contains("赛博") {
            Some(("cyber", "赛博"))
        } else if clean.contains("极光") {
            Some(("aurora", "极光"))
        } else {
            None
        };
        if let Some((style_key, style_cn)) = style_hit {
            if clean.contains("切") || clean.contains("换") || clean.contains("模式") || clean.contains("风格") {
                if self.patch_toml_kv("theme.toml", "style", toml::Value::String(style_key.into())).is_ok() {
                    let _ = self.patch_toml_kv("layout.toml", "style", toml::Value::String(style_key.into()));
                    self.cfg = PhoneUiConfig::load(&self.home_dir);
                    return Some((format!("已切换为{style_cn}风格。"), true));
                }
            }
        }
        if matches!(clean.as_str(), "浅色模式" | "亮色模式" | "切浅色模式" | "换成浅色模式" | "白色主题") {
            if self.patch_toml_kv("theme.toml", "mode", toml::Value::String("light".into())).is_ok() {
                self.cfg = PhoneUiConfig::load(&self.home_dir);
                return Some(("已切换为浅色模式。".into(), true));
            }
        }
        if matches!(clean.as_str(), "深色模式" | "暗色模式" | "切深色模式" | "换成深色模式" | "黑色主题") {
            if self.patch_toml_kv("theme.toml", "mode", toml::Value::String("dark".into())).is_ok() {
                self.cfg = PhoneUiConfig::load(&self.home_dir);
                return Some(("已切换为深色模式。".into(), true));
            }
        }

        // 5. 语音开关秒切（/home/ui/voice.toml 热重载）
        if matches!(clean.as_str(), "关闭自动朗读" | "关闭语音播报" | "静音播报" | "不要朗读") {
            if self.patch_toml_kv("voice.toml", "auto_speak", toml::Value::Boolean(false)).is_ok() {
                return Some(("已关闭语音自动朗读。".into(), false));
            }
        }
        if matches!(clean.as_str(), "开启自动朗读" | "打开自动朗读" | "开启语音播报") {
            if self.patch_toml_kv("voice.toml", "auto_speak", toml::Value::Boolean(true)).is_ok() {
                return Some(("已开启语音自动朗读。".into(), true));
            }
        }
        if matches!(clean.as_str(), "切回按住说话" | "关闭语音唤醒" | "关闭唤醒模式") {
            if self.patch_toml_kv("voice.toml", "mode", toml::Value::String("ptt".into())).is_ok() {
                return Some(("已切回按住说话模式。".into(), true));
            }
        }
        if matches!(clean.as_str(), "开启语音唤醒" | "打开语音唤醒" | "切回唤醒模式") {
            if self.patch_toml_kv("voice.toml", "mode", toml::Value::String("wake".into())).is_ok() {
                return Some(("已开启免手触语音唤醒。".into(), true));
            }
        }

        None
    }

    fn patch_toml_kv(&self, rel: &str, key: &str, val: toml::Value) -> Result<(), String> {
        let ui_dir = self.home_dir.join("ui");
        fs::create_dir_all(&ui_dir).map_err(|e| e.to_string())?;
        let path = ui_dir.join(rel);
        let mut table = fs::read_to_string(&path)
            .ok()
            .and_then(|s| toml::from_str::<toml::Table>(&s).ok())
            .unwrap_or_default();
        table.insert(key.to_string(), val);
        let out = toml::to_string_pretty(&table).map_err(|e| e.to_string())?;
        let tmp = ui_dir.join(format!("{rel}.tmp"));
        fs::write(&tmp, out).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn remove_toml_key(&self, rel: &str, key: &str) -> Result<(), String> {
        let path = self.home_dir.join("ui").join(rel);
        let Ok(raw) = fs::read_to_string(&path) else {
            return Ok(());
        };
        let Ok(mut table) = toml::from_str::<toml::Table>(&raw) else {
            return Ok(());
        };
        if table.remove(key).is_some() {
            let out = toml::to_string_pretty(&table).map_err(|e| e.to_string())?;
            fs::write(&path, out).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn trigger_prompt_inner(
        &mut self,
        idx: Option<usize>,
        label: &str,
        prompt_text: &str,
        speak_reply: bool,
    ) {
        if let Ok(mut st) = self.shared.lock() {
            if st.busy {
                return;
            }
            st.busy = true;
            st.active_action = idx;
            st.prompt_echo = Some(prompt_text.to_string());
            st.live_line = Some(format!("正在执行：{label}…"));
            st.reply_body = Some(format!("已发送「{label}」，白泽正在思考与调用工具…"));
            st.tool_status = Some("connecting aginx-agent".into());
            st.dirty = true;
        }
        let sock = self.socket_path.clone();
        let voice_dir = self.voice_dir.clone();
        let home_dir_owned = self.home_dir.clone();
        let prompt = prompt_text.to_string();
        let shared = Arc::clone(&self.shared);
        let inline_chat = self.cfg.layout.has_chat_feed();
        // Mirror voice/quick prompts into 建木 `self:baize` so voice and text chat live in one stream
        let _ = baize_common::jianmu::append_message(
            &home_dir_owned,
            &baize_common::jianmu::JianmuMessage {
                id: baize_common::jianmu::new_msg_id(),
                thread_id: baize_common::jianmu::THREAD_SELF_BAIZE.into(),
                transport: baize_common::jianmu::TRANSPORT_LOCAL_AGENT.into(),
                peer_uri: "local://baize".into(),
                direction: "out".into(),
                sender: "我".into(),
                ts: baize_common::jianmu::now_unix_secs(),
                kind: if speak_reply { "voice" } else { "text" }.into(),
                text: prompt.clone(),
                saved_path: None,
                filename: None,
                size: None,
            },
        );
        std::thread::spawn(move || {
            let mut acc = String::new();
            let res = common_send_agent_prompt(
                &sock,
                "system",
                "phone",
                &prompt,
                Duration::from_secs(120),
                |ev| {
                if let Ok(mut st) = shared.lock() {
                    match ev {
                        ShellStreamEvent::Chunk(t) => {
                            acc.push_str(&t);
                            st.live_line = Some("正在回复…".into());
                            st.reply_body = Some(acc.clone());
                            st.dirty = true;
                        }
                        ShellStreamEvent::ToolStatus { name, status } => {
                            st.tool_status = Some(format!("[{name}] {status}"));
                            st.dirty = true;
                        }
                        ShellStreamEvent::UiReload => {
                            st.ui_reload_pending = true;
                            st.dirty = true;
                        }
                    }
                }
            },
            );
            let mut tts_text: Option<String> = None;
            let mut jianmu_reply: Option<String> = None;
            if let Ok(mut st) = shared.lock() {
                st.busy = false;
                st.active_action = None;
                st.chat_reload_pending = true;
                match res {
                    Ok(done) => {
                        if !done.reply.trim().is_empty() {
                            jianmu_reply = Some(done.reply.clone());
                        }
                        if speak_reply && !done.reply.trim().is_empty() {
                            tts_text = Some(done.reply.clone());
                        }
                        if inline_chat {
                            st.reply_body = None;
                            st.prompt_echo = None;
                            st.live_line = None;
                        } else if !done.reply.is_empty() {
                            st.live_line = Some("已完成".into());
                            st.reply_body = Some(done.reply);
                        }
                        st.tool_status = None;
                        if done.ui_reloaded {
                            st.ui_reload_pending = true;
                        }
                    }
                    Err(e) => {
                        st.live_line = Some("执行失败".into());
                        st.reply_body = Some(e);
                        st.tool_status = None;
                    }
                }
                st.dirty = true;
            }
            if let Some(reply) = jianmu_reply {
                let _ = baize_common::jianmu::append_message(
                    &home_dir_owned,
                    &baize_common::jianmu::JianmuMessage {
                        id: baize_common::jianmu::new_msg_id(),
                        thread_id: baize_common::jianmu::THREAD_SELF_BAIZE.into(),
                        transport: baize_common::jianmu::TRANSPORT_LOCAL_AGENT.into(),
                        peer_uri: "local://baize".into(),
                        direction: "in".into(),
                        sender: "白泽".into(),
                        ts: baize_common::jianmu::now_unix_secs(),
                        kind: "text".into(),
                        text: reply,
                        saved_path: None,
                        filename: None,
                        size: None,
                    },
                );
            }
            if let Some(reply) = tts_text {
                let _ = fs::create_dir_all(&voice_dir);
                let tmp = voice_dir.join("speak.tmp");
                let dst = voice_dir.join("speak");
                if fs::write(&tmp, reply.as_bytes()).is_ok() {
                    let _ = fs::rename(&tmp, &dst);
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        pix: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
        time: &str,
        net: bool,
        breath: u8,
        phase: u8,
        holding: bool,
    ) {
        let (busy, active_action, prompt_echo, live_line, reply_body, tool_status) = self
            .shared
            .lock()
            .map(|s| {
                (
                    s.busy,
                    s.active_action,
                    s.prompt_echo.clone(),
                    s.live_line.clone(),
                    s.reply_body.clone(),
                    s.tool_status.clone(),
                )
            })
            .unwrap_or((false, None, None, None, None, None));

        let effective_net = net && self.last_net_warn.is_none();
        let layout = render_phone_shell(
            pix,
            pitch,
            w,
            h,
            font,
            &self.cfg,
            &FrameMeta {
                time,
                net: effective_net,
                net_warn: self.last_net_warn.as_deref(),
                breath,
                phase,
                holding,
                thinking: busy,
                active_action,
                prompt_echo: prompt_echo.as_deref(),
                live_line: live_line.as_deref(),
                reply_body: reply_body.as_deref(),
                tool_status: tool_status.as_deref(),
                chat_history: &self.chat_history,
                telemetry: &self.telemetry,
                approval: None,
                voice_status: self.voice_status.as_ref(),
            },
        );
        self.last_layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    #[test]
    fn hardware_gate_enables_phone_and_rejects_headless_box() {
        let phone_dev = hwd::from_path(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../devices/redfin/device.toml"), // D14-exempt
        )
        .unwrap();
        let box_dev = hwd::from_path(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../devices/panther-x2/device.toml"), // D14-exempt
        )
        .unwrap();

        assert!(should_start_phone_shell(&phone_dev));
        assert!(!should_start_phone_shell(&box_dev));
    }

    #[test]
    fn declarative_layout_transforms_screen_structure_and_falls_back_on_invalid() {
        let dir = std::env::temp_dir().join(format!("baize-layout-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui")).unwrap();

        // Positive: Zen giant-clock + inline chat_feed layout completely replaces default Bento
        fs::write(
            dir.join("ui/layout.toml"),
            r#"
style = "cyber"
[[block]]
type = "status_bar"
variant = "minimal"
[[block]]
type = "clock_hero"
size = "lg"
subtext = "专注模式"
[[block]]
type = "chat_feed"
flex = 1
[[block]]
type = "action_grid"
cols = 2
size = "large"
[[block]]
type = "voice_bar"
variant = "orb"
"#,
        )
        .unwrap();

        let cfg = PhoneUiConfig::load(&dir);
        assert!(!cfg.fell_back);
        assert_eq!(cfg.effective_style(), VisualStyle::Cyber);
        assert!(cfg.layout.has_chat_feed());
        assert_eq!(cfg.layout.blocks.len(), 5);

        let tel = DeviceTelemetry::default();
        let (w, h) = (720usize, 1280usize);
        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        let layout = render_phone_shell(
            &mut pix, w, w, h, &font, &cfg,
            &FrameMeta {
                time: "10:35", net: true, net_warn: None, breath: 8, phase: 4,
                holding: false, thinking: false, active_action: None,
                prompt_echo: None, live_line: None, reply_body: None, tool_status: None,
                chat_history: &[ChatMessage { is_user: true, text: "你好白泽".into() }],
                telemetry: &tel, approval: None, voice_status: None,
            },
        );
        assert_eq!(layout.block_rects.len(), 5);
        assert!(layout.voice_dock.is_some());
        assert_eq!(layout.action_rects.len(), 3);

        // Negative: unknown block type must trigger Safe Shell fallback to default layout
        fs::write(dir.join("ui/layout.toml"), "[[block]]\ntype = \"bogus_widget\"\n").unwrap();
        let bad = PhoneUiConfig::load(&dir);
        assert!(bad.fell_back);
        assert_eq!(bad.layout.blocks.len(), LayoutConfig::default().blocks.len());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_ui_loads_declarative_config_renders_and_hit_tests() {
        let dir = std::env::temp_dir().join(format!("baize-phone-ui-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/widgets")).unwrap();
        fs::write(
            dir.join("ui/theme.toml"),
            "mode = \"dark\"\naccent = \"#22c55e\"\ntitle = \"白泽手机\"\ngreeting = \"你好主人\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("ui/actions.toml"),
            "[[action]]\nkey = \"brief\"\nlabel = \"晨报\"\nprompt = \"读早报\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("ui/widgets/01-brief.toml"),
            "title = \"今日晨报\"\ncontent = \"一切正常\"\n",
        )
        .unwrap();

        let cfg = PhoneUiConfig::load(&dir);
        assert!(!cfg.fell_back);
        assert_eq!(cfg.palette().accent, 0x0022_C55E);
        assert_eq!(cfg.widgets.len(), 1);
        assert_eq!(cfg.actions.len(), 1);

        let tel = DeviceTelemetry {
            battery_pct: Some(82),
            charging: true,
            knowledge_count: 132,
            today_turns: 8,
            model_tag: "OPUS".into(),
            uptime_label: "在线 2h15m".into(),
        };

        let (w, h) = (720usize, 1280usize);
        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        let approval = ApprovalPrompt {
            title: "发布确认".into(),
            detail: "确认发布公众号草稿？".into(),
        };
        let layout = render_phone_shell(
            &mut pix, w, w, h, &font, &cfg,
            &FrameMeta {
                time: "08:15", net: true, net_warn: None, breath: 8, phase: 6,
                holding: false, thinking: false, active_action: Some(0),
                prompt_echo: Some("读早报"), live_line: None,
                reply_body: Some("**晨报摘要**\n- 机身全绿\n- 太史公等发令"),
                tool_status: Some("[ui_write] running"),
                chat_history: &[], telemetry: &tel, approval: Some(&approval), voice_status: None,
            },
        );

        assert!(pix.iter().any(|&c| c != cfg.palette().bg));
        let r = layout.action_rects[0];
        let hit = layout.hit_action(&cfg, r.x + 10, r.y + 10).unwrap();
        assert_eq!(hit.key, "brief");
        assert_eq!(layout.hit_approval(layout.approve_rect.x + 10, layout.approve_rect.y + 10), Some(true));
        assert_eq!(layout.hit_approval(layout.reject_rect.x + 10, layout.reject_rect.y + 10), Some(false));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_ui_malformed_toml_triggers_safe_shell_fallback() {
        let dir = std::env::temp_dir().join(format!("baize-phone-ui-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::write(dir.join("ui/theme.toml"), "accent = [broken").unwrap();

        let cfg = PhoneUiConfig::load(&dir);
        assert!(cfg.fell_back);
        assert_eq!(cfg.theme.title, "baize · 白泽");
        assert_eq!(cfg.palette().accent, 0x0022_D3EE);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_runtime_triggers_action_and_hot_reloads_ui() {
        let dir = std::env::temp_dir().join(format!("baize-phone-rt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::write(dir.join("ui/theme.toml"), "title = \"旧标题\"\n").unwrap();
        fs::write(
            dir.join("ui/actions.toml"),
            "[[action]]\nkey = \"theme\"\nlabel = \"换主题\"\nprompt = \"换个新标题\"\n",
        )
        .unwrap();

        let sock = dir.join("agent.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let ui_theme = dir.join("ui/theme.toml");

        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut req = String::new();
            let _ = r.read_line(&mut req).unwrap();

            fs::write(&ui_theme, "title = \"白泽新皮肤\"\naccent = \"#f97316\"\n").unwrap();

            for line in [
                r#"{"jsonrpc":"2.0","method":"agent/event","params":{"event":"tool_status","name":"ui_write","status":"running"}}"#,
                r#"{"jsonrpc":"2.0","method":"agent/event","params":{"event":"ui_reload"}}"#,
                r#"{"jsonrpc":"2.0","method":"agent/event","params":{"event":"chunk","text":"已换新皮肤"}}"#,
                r#"{"jsonrpc":"2.0","id":1,"result":{"reply":"已换新皮肤","stopReason":"end_turn","steps":2,"uiReloaded":true}}"#,
            ] {
                writeln!(s, "{line}").unwrap();
            }
            s.flush().unwrap();
        });

        let mut rt = PhoneShellRuntime::new(dir.clone(), sock.clone());
        assert!(rt.is_active());
        assert_eq!(rt.cfg.theme.title, "旧标题");

        let act = rt.cfg.actions[0].clone();
        rt.trigger_action(Some(0), &act);

        for _ in 0..80 {
            rt.poll();
            if rt.cfg.theme.title == "白泽新皮肤" {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        srv.join().unwrap();
        assert_eq!(rt.cfg.theme.title, "白泽新皮肤");
        assert_eq!(rt.cfg.palette().accent, 0x00F9_7316);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_net_status_tracks_net_watch_warn_file() {
        let dir = std::env::temp_dir().join(format!("baize-phone-netwarn-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let warn = dir.join("net");

        assert!(live_net_ok(true, &warn));
        assert_eq!(read_net_warning(&warn), None);

        fs::write(&warn, "无网络 · 自动重连中\n").unwrap();
        assert!(!live_net_ok(true, &warn));
        assert_eq!(read_net_warning(&warn).as_deref(), Some("无网络 · 自动重连中"));

        let _ = fs::remove_file(&warn);
        assert!(!live_net_ok(false, &warn));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_runtime_voice_handoff_runs_agent_emits_speak_and_handles_asr_error() {
        let dir = std::env::temp_dir().join(format!("baize-phone-voice-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let voice_dir = dir.join("voice");
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::create_dir_all(&voice_dir).unwrap();

        let sock = dir.join("agent.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut req = String::new();
            r.read_line(&mut req).unwrap();
            let v: Value = serde_json::from_str(&req).unwrap();
            assert_eq!(v["params"]["message"], "帮我改成禅意时钟");
            writeln!(
                s,
                r#"{{"jsonrpc":"2.0","id":1,"result":{{"reply":"已为你切换禅意大时钟。","uiReloaded":false}}}}"#
            )
            .unwrap();
            s.flush().unwrap();
        });

        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            sock.clone(),
            dir.join("net-warn"),
            voice_dir.clone(),
        );
        // Render once so voice_dock geometry exists and test hit_voice_bar
        let (w, h) = (720usize, 1280usize);
        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        rt.render(&mut pix, w, w, h, &font, "11:25", true, 8, 2, false);
        let vd = rt.last_layout.as_ref().unwrap().voice_dock.unwrap();
        assert!(rt.hit_voice_bar(vd.x + vd.w / 2, vd.y + vd.h / 2));
        assert!(!rt.hit_voice_bar(vd.x + vd.w / 2, 40));

        // Positive: poll writes phone_ui marker, consumes heard text, streams agent, emits speak
        rt.on_voice_released();
        fs::write(
            voice_dir.join("heard"),
            r#"{"seq":1,"text":"帮我改成禅意时钟"}"#,
        )
        .unwrap();

        let speak_path = voice_dir.join("speak");
        for _ in 0..80 {
            rt.poll();
            if speak_path.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        srv.join().unwrap();
        assert!(voice_dir.join("phone_ui").exists());
        assert_eq!(
            fs::read_to_string(&speak_path).unwrap(),
            "已为你切换禅意大时钟。"
        );
        let _ = fs::remove_file(&speak_path);

        // Negative: ASR miss error clears recognizing without emitting speak
        rt.on_voice_released();
        fs::write(
            voice_dir.join("heard"),
            r#"{"seq":2,"error":"没听清，请按住再说一次"}"#,
        )
        .unwrap();
        assert!(rt.poll());
        assert!(!speak_path.exists());
        assert_eq!(
            rt.shared.lock().unwrap().live_line.as_deref(),
            Some("没听清，请按住再说一次")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn font_scale_resolves_layout_over_theme_and_clamps_bounds() {
        let dir = std::env::temp_dir().join(format!("baize-font-scale-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui")).unwrap();

        // Theme-only scale
        fs::write(dir.join("ui/theme.toml"), "font_scale = 1.35\n").unwrap();
        let c1 = PhoneUiConfig::load(&dir);
        assert!((c1.effective_font_scale() - 1.35).abs() < 1e-4);

        // Layout overrides theme
        fs::write(
            dir.join("ui/layout.toml"),
            "font_scale = 1.5\n[[block]]\ntype = \"chat_feed\"\nflex = 1\n",
        )
        .unwrap();
        let c2 = PhoneUiConfig::load(&dir);
        assert!((c2.effective_font_scale() - 1.5).abs() < 1e-4);

        // Extreme values clamp safely (negative bounds check)
        fs::write(
            dir.join("ui/layout.toml"),
            "font_scale = 99.0\n[[block]]\ntype = \"chat_feed\"\nflex = 1\n",
        )
        .unwrap();
        let c3 = PhoneUiConfig::load(&dir);
        assert!((c3.effective_font_scale() - 1.65).abs() < 1e-4);

        fs::write(
            dir.join("ui/layout.toml"),
            "font_scale = 0.1\n[[block]]\ntype = \"chat_feed\"\nflex = 1\n",
        )
        .unwrap();
        let c4 = PhoneUiConfig::load(&dir);
        assert!((c4.effective_font_scale() - 0.8).abs() < 1e-4);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_shell_voice_state_wakes_screen_and_tracks_custom_wake_word() {
        let dir = std::env::temp_dir().join(format!("baize-voice-state-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let voice_dir = dir.join("voice");
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::create_dir_all(&voice_dir).unwrap();

        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            dir.join("missing.sock"),
            dir.join("net-warn"),
            voice_dir.clone(),
        );

        // Standby state: does not wake screen, records custom wake_word
        fs::write(
            voice_dir.join("state"),
            r#"{"mode":"wake","state":"standby","wake_word":"小星"}"#,
        )
        .unwrap();
        assert!(rt.poll());
        assert!(!rt.take_screen_wake());
        assert!(!rt.is_voice_active());
        assert_eq!(rt.voice_status.as_ref().unwrap().wake_word, "小星");

        // Transition to awake raises one-shot screen wake flag + activates waveform
        std::thread::sleep(Duration::from_millis(130));
        fs::write(
            voice_dir.join("state"),
            r#"{"mode":"wake","state":"awake","wake_word":"小星"}"#,
        )
        .unwrap();
        assert!(rt.poll());
        assert!(rt.is_voice_active());
        assert!(rt.take_screen_wake());
        assert!(!rt.take_screen_wake()); // consumed once

        // Renders cleanly with live custom wake status
        let (w, h) = (720usize, 1280usize);
        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        rt.render(&mut pix, w, w, h, &font, "14:30", true, 8, 4, false);
        assert!(rt.last_layout.as_ref().unwrap().voice_dock.is_some());

        // Busy voice prompt queues cleanly and "取消排队" clears it
        rt.shared.lock().unwrap().busy = true;
        rt.trigger_voice_prompt("查一下北京天气");
        assert_eq!(
            rt.shared.lock().unwrap().queued_voice_prompt.as_deref(),
            Some("查一下北京天气")
        );
        rt.trigger_voice_prompt("取消排队");
        assert!(rt.shared.lock().unwrap().queued_voice_prompt.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn instant_local_fast_path_handles_simple_commands_and_passes_complex_to_llm() {
        let dir = std::env::temp_dir().join(format!("baize-instant-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let voice_dir = dir.join("voice");
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::create_dir_all(&voice_dir).unwrap();
        fs::write(dir.join("ui/theme.toml"), "mode = \"dark\"\nstyle = \"aurora\"\nfont_scale = 1.0\n").unwrap();

        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            dir.join("missing.sock"),
            dir.join("net-warn"),
            voice_dir.clone(),
        );

        // Positive 1: font scale bump runs locally without touching socket
        let (msg, speak) = rt.try_instant_local_command("把字号放大一点。").expect("instant font bump");
        assert!(speak && msg.contains("1.15"));
        assert!((rt.cfg.effective_font_scale() - 1.15).abs() < 1e-3);

        // Positive 2: style & light mode switch locally
        let (msg, _) = rt.try_instant_local_command("切禅意风格").expect("instant style");
        assert!(msg.contains("禅意"));
        assert_eq!(rt.cfg.effective_style(), VisualStyle::Zen);
        let (msg, _) = rt.try_instant_local_command("浅色模式").expect("instant light");
        assert!(msg.contains("浅色"));
        assert_eq!(rt.cfg.theme.mode, "light");

        // Positive 3: mute auto_speak writes voice.toml and sets should_speak=false
        let (_, speak) = rt.try_instant_local_command("关闭自动朗读").expect("instant mute");
        assert!(!speak);
        assert!(fs::read_to_string(dir.join("ui/voice.toml")).unwrap().contains("auto_speak = false"));

        // Negative: compound / weather / long queries MUST return None so LLM handles them
        assert!(rt.try_instant_local_command("把字号放大一点然后查天气").is_none());
        assert!(rt.try_instant_local_command("明天上海天气怎么样").is_none());
        assert!(rt.try_instant_local_command("帮我做一个数独小游戏放在主屏上").is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn zen_layout_docks_footer_and_modal_reply_blocks_clickthrough() {
        let dir = std::env::temp_dir().join(format!("baize-modal-zorder-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let voice_dir = dir.join("voice");
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::create_dir_all(&voice_dir).unwrap();
        // Exact Zen layout (no flex blocks) + 4 actions (2 rows in 3 cols, matching OLED phone profile)
        fs::write(
            dir.join("ui/layout.toml"),
            r#"
style = "zen"
[[block]]
type = "status_bar"
variant = "minimal"
[[block]]
type = "clock_hero"
size = "lg"
[[block]]
type = "quote"
title = "今日一言"
text = "应无所住"
[[block]]
type = "beast_orb"
size = "compact"
[[block]]
type = "action_grid"
cols = 3
size = "compact"
[[block]]
type = "voice_bar"
variant = "orb"
"#,
        )
        .unwrap();
        fs::write(
            dir.join("ui/actions.toml"),
            r#"
[[action]]
key = "brief"
label = "读晨报"
prompt = "晨报"
[[action]]
key = "status"
label = "看状态"
prompt = "状态"
[[action]]
key = "morph"
label = "变形"
prompt = "变形"
[[action]]
key = "speedgame"
label = "手速挑战"
app = "speedgame"
prompt = "游戏"
"#,
        )
        .unwrap();

        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            dir.join("missing.sock"),
            dir.join("net-warn"),
            voice_dir.clone(),
        );
        let (w, h) = (1080usize, 2340usize); // D14-exempt: fixture panel geometry
        let font = [[0u8; 8]; 128];

        // 1. Positive: base render without modal — trailing action_grid + voice_bar must dock
        //    to the bottom thumb zone (below 70% of screen), never piled up at mid-screen.
        let mut pix_base = vec![0u32; w * h];
        rt.render(&mut pix_base, w, w, h, &font, "16:38", true, 8, 4, false);
        let layout = rt.last_layout.as_ref().unwrap().clone();
        assert_eq!(layout.action_rects.len(), 4);
        let game_rect = layout.action_rects[3];
        assert!(
            game_rect.y > h * 75 / 100,
            "action_grid row 2 must dock near bottom thumb zone, got y={}",
            game_rect.y
        );
        assert!(
            layout.reply_sheet.h >= 1200,
            "modal reply sheet must have generous readable height, got h={}",
            layout.reply_sheet.h
        );
        // Dismiss pill must be nowhere near the bottom action buttons!
        assert!(
            layout.dismiss_pill.y + layout.dismiss_pill.h + 400 < game_rect.y,
            "dismiss_pill (y={}) must never sit on top of game button (y={})",
            layout.dismiss_pill.y,
            game_rect.y
        );
        // When modal is closed, tapping game_rect hits `speedgame`
        assert_eq!(
            rt.hit_action(game_rect.x + 20, game_rect.y + 20)
                .map(|(_, a)| a.key),
            Some("speedgame".to_string())
        );

        // 2. Negative (click-through prevention) + modal scrim verification:
        //    Open floating Reply Sheet -> scrim dims screen outside sheet, hit_action MUST
        //    return None even at exact game button coords, and modal handler consumes + closes!
        rt.shared.lock().unwrap().reply_body = Some("测试浮窗回复内容".into());
        let mut pix_modal = vec![0u32; w * h];
        rt.render(&mut pix_modal, w, w, h, &font, "16:38", true, 8, 4, false);
        assert!(rt.is_reply_overlay_open());
        // Full-screen scrim must visually darken pixels outside the modal sheet (e.g. top status area)
        assert_ne!(pix_base[60 * w + 100], pix_modal[60 * w + 100]);

        // Even tapping directly on the underlying game button MUST NOT fire hit_action!
        assert!(
            rt.hit_action(game_rect.x + 20, game_rect.y + 20).is_none(),
            "hit_action must not click through an open modal reply sheet"
        );
        // Modal handler consumes tap on dimmed backdrop and closes cleanly
        assert!(rt.handle_reply_overlay_tap(game_rect.x + 20, game_rect.y + 20));
        assert!(!rt.is_reply_overlay_open());

        // 3. Positive: even while busy, tapping `X 收起` still closes (never traps user),
        //    while tapping outside still swallows click-through without firing underlying actions.
        {
            let mut st = rt.shared.lock().unwrap();
            st.busy = true;
            st.reply_body = Some("正在思考…".into());
        }
        assert!(rt.hit_action(game_rect.x + 20, game_rect.y + 20).is_none());
        assert!(rt.handle_reply_overlay_tap(game_rect.x + 20, game_rect.y + 20));
        assert!(rt.is_reply_overlay_open(), "busy backdrop tap swallows without dismiss");
        let dp = layout.dismiss_pill;
        assert!(rt.handle_reply_overlay_tap(dp.x + dp.w / 2, dp.y + dp.h / 2));
        assert!(!rt.is_reply_overlay_open(), "dismiss pill always closes modal");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_ui_auto_discovers_apps_and_voice_launches_without_llm() {
        let dir = std::env::temp_dir().join(format!("baize-app-disc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let voice_dir = dir.join("voice");
        fs::create_dir_all(dir.join("ui/apps/racing")).unwrap();
        fs::create_dir_all(dir.join("ui/apps/sudoku")).unwrap();
        fs::create_dir_all(&voice_dir).unwrap();
        fs::write(
            dir.join("ui/actions.toml"),
            "[[action]]\nkey = \"brief\"\nlabel = \"读晨报\"\nprompt = \"读晨报\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("ui/apps/racing/index.html"),
            "<!doctype html><html><head><title>极速飞车 · baize</title></head><body>ok</body></html>",
        )
        .unwrap();
        fs::write(
            dir.join("ui/apps/sudoku/index.html"),
            "<!doctype html><html><head><title>数独 · baize</title></head><body>ok</body></html>",
        )
        .unwrap();

        // Positive 1: PhoneUiConfig::load auto-discovers apps not manually listed in actions.toml
        let cfg = PhoneUiConfig::load(&dir);
        assert!(cfg.actions.iter().any(|a| a.app == "racing" && a.label == "极速飞车"));
        assert!(cfg.actions.iter().any(|a| a.app == "sudoku" && a.label == "数独"));

        // Positive 2: instant voice command "打开极速飞车" writes .open_app without LLM
        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            dir.join("missing.sock"),
            dir.join("net-warn"),
            voice_dir.clone(),
        );
        let (msg, speak, show_sheet) = rt
            .try_instant_local_command_ex("打开极速飞车")
            .expect("instant app launch");
        assert!(speak && !show_sheet && msg.contains("极速飞车"));
        let sig = fs::read_to_string(dir.join("ui/.open_app")).unwrap();
        assert!(sig.contains("\"racing\""));

        // Positive 3: "恢复主屏" emits close signal
        let (msg, _, _) = rt
            .try_instant_local_command_ex("恢复主屏")
            .expect("instant close");
        assert!(msg.contains("主屏"));
        let sig2 = fs::read_to_string(dir.join("ui/.open_app")).unwrap();
        assert!(sig2.contains("\"close\":true"));

        // Negative: creation request "做一个极速飞车游戏" MUST NOT hijack to instant launch (must go to LLM)
        assert!(rt.try_instant_local_command_ex("做一个极速飞车游戏").is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
