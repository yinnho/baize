//! L3 Phone Shell Live Runtime & `aginx-agent` UDS Bridge (`SHELL.md`).
//!
//! Bridges `diting` Web Desktop with `aginx-voice` (hands-free wake, ASR handoff, TTS playback,
//! hardware volume OSD), `aginx-agent` (streaming UDS chat + 0-LLM local fast path), and a
//! minimal 2-button recovery surface when `diting` is temporarily unavailable.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use baize_common::DEFAULT_AGENT_SOCKET;
use baize_common::{send_agent_prompt as common_send_agent_prompt, AgentStreamEvent as ShellStreamEvent};
use serde_json::{json, Value};

use crate::apps_host::discover_apps;
use crate::gfx::{fill_glass_rect, fill_rect, ui_text_centered, Rect};
pub use crate::ui_config::*;

#[derive(Debug, Default)]
struct LiveAgentState {
    busy: bool,
    prompt_echo: Option<String>,
    live_line: Option<String>,
    reply_body: Option<String>,
    queued_voice_prompt: Option<String>,
    ui_reload_pending: bool,
    dirty: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAction {
    ReloadDesktop,
    OpenTerminal,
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
    pending_vol_hud: Option<u8>,
    last_vol_seq: u64,
    recovery_reload_rect: Rect,
    recovery_term_rect: Rect,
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
        let last_net_warn = read_net_warning(&net_warn_path);
        Self {
            home_dir,
            socket_path,
            net_warn_path,
            voice_dir,
            cfg,
            telemetry,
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
            pending_vol_hud: None,
            last_vol_seq: 0,
            recovery_reload_rect: Rect::default(),
            recovery_term_rect: Rect::default(),
        }
    }

    pub fn take_screen_wake(&mut self) -> bool {
        std::mem::take(&mut self.screen_wake_pending)
    }

    /// Consume a hardware Volume+/Volume- HUD notification written by `aginx-voice`.
    pub fn take_vol_hud(&mut self) -> Option<u8> {
        self.pending_vol_hud.take()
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
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(10));
        if due {
            self.voice_marker_at = Some(Instant::now());
            let marker = self.voice_dir.join("phone_ui");
            let _ = fs::create_dir_all(&self.voice_dir);
            let _ = fs::write(&marker, "1\n");
        }
    }

    pub fn reload_ui_config(&mut self) {
        self.cfg = PhoneUiConfig::load(&self.home_dir);
        self.telemetry = DeviceTelemetry::sample(&self.home_dir);
    }

    /// Live JSON telemetry + voice + reply snapshot pushed to fullscreen Web Desktop (`window.baize.sys()`).
    pub fn web_sys_snapshot(&self, time: &str, date: &str, boot_net_ok: bool) -> Value {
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
        let (cell_label, cell_bars, cell_connected) =
            crate::settings_cellular::read_cached_bar_badge();
        let (wifi_enabled, wifi_connected) = crate::settings_wifi::read_cached_wifi_bar_state();
        json!({
            "time": time,
            "date": date,
            "battery_pct": self.telemetry.battery_pct,
            "charging": self.telemetry.charging,
            "net": net || cell_connected,
            "wifi_enabled": wifi_enabled,
            "wifi_connected": wifi_connected,
            "cell_label": cell_label,
            "cell_bars": cell_bars,
            "cell_connected": cell_connected,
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
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(120));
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

    fn poll_vol_hud(&mut self) -> bool {
        let p = self.voice_dir.join("vol_hud");
        if !p.exists() {
            return false;
        }
        let Ok(raw) = fs::read_to_string(&p) else {
            return false;
        };
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            return false;
        };
        let seq = v.get("seq").and_then(|n| n.as_u64()).unwrap_or(0);
        let vol = v.get("vol").and_then(|n| n.as_u64()).map(|n| n.min(100) as u8);
        if seq != 0 && seq != self.last_vol_seq
            && let Some(vol) = vol
        {
            self.last_vol_seq = seq;
            self.pending_vol_hud = Some(vol);
            let _ = fs::remove_file(&p);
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
        if let Some(text) = v.get("text").and_then(|s| s.as_str()).map(str::trim)
            && !text.is_empty()
        {
            self.voice_notice_until = None;
            self.screen_wake_pending = true;
            self.trigger_voice_prompt(text);
            return true;
        }
        if let Some(err) = v.get("error").and_then(|s| s.as_str()).map(str::trim)
            && !err.is_empty()
        {
            if let Ok(mut st) = self.shared.lock()
                && !st.busy
            {
                st.live_line = Some(err.to_string());
                st.dirty = true;
            }
            self.voice_notice_until = Some(Instant::now() + Duration::from_secs(3));
            return true;
        }
        false
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        self.ensure_voice_marker();
        if self.poll_voice_state() {
            changed = true;
        }
        if self.poll_vol_hud() {
            changed = true;
        }
        if self.poll_voice_heard() {
            changed = true;
        }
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
        if let Some(until) = self.recognizing_until
            && Instant::now() >= until
        {
            self.recognizing_until = None;
            if let Ok(mut st) = self.shared.lock()
                && !st.busy
                && st.live_line.as_deref() == Some("识别语音中…")
            {
                st.live_line = Some("语音服务未响应，请重试".into());
                st.dirty = true;
            }
            self.voice_notice_until = Some(Instant::now() + Duration::from_secs(3));
            changed = true;
        }
        if let Some(until) = self.voice_notice_until
            && Instant::now() >= until
        {
            self.voice_notice_until = None;
            if let Ok(mut st) = self.shared.lock()
                && !st.busy
                && st.reply_body.is_none()
            {
                st.live_line = None;
                st.dirty = true;
            }
            changed = true;
        }
        let mut need_reload = false;
        if let Ok(mut st) = self.shared.lock() {
            if st.dirty {
                st.dirty = false;
                changed = true;
            }
            if st.ui_reload_pending {
                st.ui_reload_pending = false;
                need_reload = true;
            }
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
            if fresh.theme != self.cfg.theme || fresh.fell_back != self.cfg.fell_back {
                self.cfg = fresh;
                changed = true;
            }
        }
        changed
    }

    pub fn dismiss_reply(&mut self) {
        self.voice_notice_until = None;
        if let Ok(mut st) = self.shared.lock() {
            st.prompt_echo = None;
            st.live_line = None;
            st.reply_body = None;
            st.dirty = true;
        }
    }

    pub fn on_voice_hold_start(&mut self) {
        self.recognizing_until = None;
        self.voice_notice_until = None;
        let _ = fs::remove_file(self.voice_dir.join("speak"));
        if let Ok(mut st) = self.shared.lock()
            && !st.busy
        {
            st.live_line = Some("正在聆听，松开即可发送…".into());
            st.dirty = true;
        }
    }

    pub fn on_voice_released(&mut self) {
        self.voice_notice_until = None;
        self.recognizing_until = Some(Instant::now() + Duration::from_secs(12));
        if let Ok(mut st) = self.shared.lock()
            && !st.busy
        {
            st.live_line = Some("识别语音中…".into());
            st.dirty = true;
        }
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
        if let Some((reply, should_speak, show_sheet)) = self.try_instant_local_command_ex(trimmed) {
            if let Ok(mut st) = self.shared.lock() {
                st.prompt_echo = Some(trimmed.to_string());
                st.live_line = Some(reply.clone());
                st.reply_body = if show_sheet { Some(reply.clone()) } else { None };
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
        if let Ok(mut st) = self.shared.lock()
            && st.busy
        {
            st.queued_voice_prompt = Some(trimmed.to_string());
            let preview: String = trimmed.chars().take(14).collect();
            st.live_line = Some(format!("已排队：{preview}"));
            st.dirty = true;
            return;
        }
        let short: String = trimmed.chars().take(18).collect();
        let label = if trimmed.chars().count() > 18 {
            format!("「{short}…」")
        } else {
            format!("「{short}」")
        };
        self.trigger_prompt_inner(&label, trimmed, true);
    }

    /// 0-LLM local fast path: instant home return, installed app launch, time/battery/theme/voice toggles.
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

        if matches!(
            clean.as_str(),
            "恢复主屏" | "回到主屏" | "回主屏" | "返回主屏" | "退出游戏" | "关闭游戏" | "退出微应用" | "退出应用"
        ) {
            self.write_open_app_signal(&json!({ "close": true }));
            return Some(("已回到主屏。".into(), true, false));
        }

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
                let apps = discover_apps(&self.home_dir);
                if let Some(app) = apps.iter().find(|a| {
                    let id = a.get("id").and_then(|s| s.as_str()).unwrap_or("");
                    let title = a.get("title").and_then(|s| s.as_str()).unwrap_or("");
                    !id.is_empty()
                        && (title == target_name
                            || id.eq_ignore_ascii_case(target_name)
                            || (!title.is_empty() && title.contains(target_name))
                            || (!title.is_empty() && target_name.contains(title)))
                }) {
                    let app_id = app.get("id").and_then(|s| s.as_str()).unwrap_or("");
                    let label = app
                        .get("title")
                        .and_then(|s| s.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(app_id);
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
        if let Ok(s) = serde_json::to_string(payload)
            && fs::write(&tmp, s.as_bytes()).is_ok()
        {
            let _ = fs::rename(&tmp, &dst);
        }
    }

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
        for multi in ["然后", "并且", "顺便", "接着", "再帮", "帮我写", "游戏", "晨报", "天气"] {
            if clean.contains(multi) {
                return None;
            }
        }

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
                if self
                    .patch_toml_kv("theme.toml", "font_scale", toml::Value::Float(rounded as f64))
                    .is_ok()
                {
                    self.cfg = PhoneUiConfig::load(&self.home_dir);
                    return Some((format!("已将全局字号调为 {:.2} 倍。", rounded), true));
                }
            }
        }

        if matches!(clean.as_str(), "浅色模式" | "亮色模式" | "切浅色模式" | "换成浅色模式" | "白色主题")
            && self
                .patch_toml_kv("theme.toml", "mode", toml::Value::String("light".into()))
                .is_ok()
        {
            self.cfg = PhoneUiConfig::load(&self.home_dir);
            return Some(("已切换为浅色模式。".into(), true));
        }
        if matches!(clean.as_str(), "深色模式" | "暗色模式" | "切深色模式" | "换成深色模式" | "黑色主题")
            && self
                .patch_toml_kv("theme.toml", "mode", toml::Value::String("dark".into()))
                .is_ok()
        {
            self.cfg = PhoneUiConfig::load(&self.home_dir);
            return Some(("已切换为深色模式。".into(), true));
        }

        if matches!(clean.as_str(), "关闭自动朗读" | "关闭语音播报" | "静音播报" | "不要朗读")
            && self
                .patch_toml_kv("voice.toml", "auto_speak", toml::Value::Boolean(false))
                .is_ok()
        {
            return Some(("已关闭语音自动朗读。".into(), false));
        }
        if matches!(clean.as_str(), "开启自动朗读" | "打开自动朗读" | "开启语音播报")
            && self
                .patch_toml_kv("voice.toml", "auto_speak", toml::Value::Boolean(true))
                .is_ok()
        {
            return Some(("已开启语音自动朗读。".into(), true));
        }
        if matches!(clean.as_str(), "切回按住说话" | "关闭语音唤醒" | "关闭唤醒模式")
            && self
                .patch_toml_kv("voice.toml", "mode", toml::Value::String("ptt".into()))
                .is_ok()
        {
            return Some(("已切回按住说话模式。".into(), true));
        }
        if matches!(clean.as_str(), "开启语音唤醒" | "打开语音唤醒" | "切回唤醒模式")
            && self
                .patch_toml_kv("voice.toml", "mode", toml::Value::String("wake".into()))
                .is_ok()
        {
            return Some(("已开启免手触语音唤醒。".into(), true));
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

    fn trigger_prompt_inner(&mut self, label: &str, prompt_text: &str, speak_reply: bool) {
        if let Ok(mut st) = self.shared.lock() {
            if st.busy {
                return;
            }
            st.busy = true;
            st.prompt_echo = Some(prompt_text.to_string());
            st.live_line = Some(format!("正在执行：{label}…"));
            st.reply_body = Some(format!("已发送「{label}」，白泽正在思考与调用工具…"));
            st.dirty = true;
        }
        let sock = self.socket_path.clone();
        let voice_dir = self.voice_dir.clone();
        let home_dir_owned = self.home_dir.clone();
        let prompt = prompt_text.to_string();
        let shared = Arc::clone(&self.shared);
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
                ..Default::default()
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
                                st.live_line = Some(format!("[{name}] {status}"));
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
                match res {
                    Ok(done) => {
                        if !done.reply.trim().is_empty() {
                            jianmu_reply = Some(done.reply.clone());
                        }
                        if speak_reply && !done.reply.trim().is_empty() {
                            tts_text = Some(done.reply.clone());
                        }
                        if !done.reply.is_empty() {
                            st.live_line = Some("已完成".into());
                            st.reply_body = Some(done.reply);
                        }
                        if done.ui_reloaded {
                            st.ui_reload_pending = true;
                        }
                    }
                    Err(e) => {
                        st.live_line = Some("执行失败".into());
                        st.reply_body = Some(e);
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
                        ..Default::default()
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

    /// Minimal emergency recovery screen shown ONLY when `diting` Web Desktop crashes or
    /// disconnects (replaces the retired 4,000-line pixel grid Safe Shell).
    pub fn render_recovery(
        &mut self,
        pix: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
        time: &str,
    ) {
        fill_rect(pix, pitch, w, h, 0, 0, w as i32, h as i32, 0x000A_2138);
        let sf = crate::chrome::ui_scale(w, h);
        let cx = (w / 2) as i32;
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            cx,
            (h as f32 * 0.24) as i32,
            time,
            88.0 * sf,
            0,
            true,
            0x00F8_FAFC,
        );
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            cx,
            (h as f32 * 0.42) as i32,
            "白泽桌面正在恢复",
            34.0 * sf,
            0,
            true,
            0x00E2_E8F0,
        );
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            cx,
            (h as f32 * 0.47) as i32,
            "轻触下方按钮重新加载 Web 桌面或进入终端",
            24.0 * sf,
            0,
            false,
            0x0094_A3B8,
        );

        let btn_w = ((w as f32) * 0.64).round() as usize;
        let btn_h = (96.0 * sf).round() as usize;
        let bx = (w.saturating_sub(btn_w)) / 2;
        let y1 = (h as f32 * 0.58) as usize;
        let y2 = y1 + btn_h + (28.0 * sf) as usize;
        self.recovery_reload_rect = Rect {
            x: bx,
            y: y1,
            w: btn_w,
            h: btn_h,
        };
        self.recovery_term_rect = Rect {
            x: bx,
            y: y2,
            w: btn_w,
            h: btn_h,
        };

        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            self.recovery_reload_rect,
            btn_h / 2,
            0x000E_A5E9,
            0x0002_84C7,
            0x0038_BDF8,
            0x000E_A5E9,
            255,
            None,
        );
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            cx,
            (y1 as f32 + (btn_h as f32 - 30.0 * sf) * 0.44) as i32,
            "重新加载桌面",
            30.0 * sf,
            0,
            true,
            0x00FF_FFFF,
        );

        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            self.recovery_term_rect,
            btn_h / 2,
            0x001E_293B,
            0x000F_172A,
            0x0033_4155,
            0x001E_293B,
            255,
            None,
        );
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            cx,
            (y2 as f32 + (btn_h as f32 - 28.0 * sf) * 0.44) as i32,
            "打开原生终端",
            28.0 * sf,
            0,
            true,
            0x00E2_E8F0,
        );
    }

    pub fn hit_recovery(&self, x: usize, y: usize) -> Option<RecoveryAction> {
        if self.recovery_reload_rect.contains(x, y) {
            Some(RecoveryAction::ReloadDesktop)
        } else if self.recovery_term_rect.contains(x, y) {
            Some(RecoveryAction::OpenTerminal)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    #[test]
    fn hardware_gate_enables_phone_and_rejects_headless_box() {
        let phone = hwd::from_path(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../devices/redfin/device.toml" // D14-exempt: committed device profile
        )))
        .expect("load phone profile");
        assert!(should_start_phone_shell(&phone));

        let headless = hwd::from_path(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../devices/panther-x2/device.toml" // D14-exempt: committed device profile
        )))
        .expect("load headless profile");
        assert!(!should_start_phone_shell(&headless));
    }

    #[test]
    fn live_net_status_tracks_net_watch_warn_file() {
        let p = std::env::temp_dir().join(format!("baize-net-warn-{}", std::process::id()));
        let _ = fs::remove_file(&p);
        assert!(live_net_ok(true, &p));
        assert!(!live_net_ok(false, &p));
        fs::write(&p, "wlan0 down\n").unwrap();
        assert!(!live_net_ok(true, &p));
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn theme_config_loads_clamps_font_scale_and_falls_back_on_broken_toml() {
        let dir = std::env::temp_dir().join(format!("baize-theme-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui")).unwrap();

        fs::write(dir.join("ui/theme.toml"), "mode = \"light\"\nfont_scale = 9.0\n").unwrap();
        let cfg = PhoneUiConfig::load(&dir);
        assert!(!cfg.fell_back);
        assert_eq!(cfg.theme.mode, "light");
        assert!((cfg.effective_font_scale() - 1.65).abs() < 0.01);

        // Negative: malformed TOML falls back safely without panic
        fs::write(dir.join("ui/theme.toml"), "accent = [broken").unwrap();
        let bad = PhoneUiConfig::load(&dir);
        assert!(bad.fell_back);
        assert_eq!(bad.theme.mode, "dark");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recovery_screen_renders_and_hit_tests_two_buttons() {
        let dir = std::env::temp_dir().join(format!("baize-rec-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut rt = PhoneShellRuntime::new(dir.clone(), dir.join("missing.sock"));
        let font = crate::font::font_init();
        let (w, h) = (720, 1280);
        let mut pix = vec![0u32; w * h];
        rt.render_recovery(&mut pix, w, w, h, &font, "08:30");

        let rx = rt.recovery_reload_rect.x + rt.recovery_reload_rect.w / 2;
        let ry = rt.recovery_reload_rect.y + rt.recovery_reload_rect.h / 2;
        assert_eq!(rt.hit_recovery(rx, ry), Some(RecoveryAction::ReloadDesktop));

        let tx = rt.recovery_term_rect.x + rt.recovery_term_rect.w / 2;
        let ty = rt.recovery_term_rect.y + rt.recovery_term_rect.h / 2;
        assert_eq!(rt.hit_recovery(tx, ty), Some(RecoveryAction::OpenTerminal));
        assert_eq!(rt.hit_recovery(10, 10), None);
    }

    #[test]
    fn instant_local_fast_path_handles_apps_theme_and_vol_hud() {
        let dir = std::env::temp_dir().join(format!("baize-fast-path-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/apps/sudoku")).unwrap();
        fs::write(
            dir.join("ui/apps/sudoku/index.html"),
            "<html><head><title>数独</title></head><body>ok</body></html>",
        )
        .unwrap();
        let voice_dir = dir.join("voice");
        fs::create_dir_all(&voice_dir).unwrap();

        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            dir.join("missing.sock"),
            dir.join("warn"),
            voice_dir.clone(),
        );

        // Positive: voice launch discovered mini-app without actions.toml
        let (msg, speak, _) = rt.try_instant_local_command_ex("打开数独").expect("open app");
        assert!(msg.contains("数独") && speak);
        let sig = fs::read_to_string(dir.join("ui/.open_app")).unwrap();
        assert!(sig.contains("\"sudoku\""));

        // Positive: theme light/dark fast toggle
        let (m2, _) = rt.try_instant_local_command("切浅色模式").expect("light mode");
        assert!(m2.contains("浅色"));
        assert_eq!(rt.cfg.theme.mode, "light");

        // Negative: complex/creative prompt passes through to LLM
        assert!(rt.try_instant_local_command_ex("帮我写一个贪吃蛇游戏").is_none());

        // Positive: vol_hud notification polled & consumed once
        fs::write(voice_dir.join("vol_hud"), r#"{"seq":42,"vol":62}"#).unwrap();
        assert!(rt.poll());
        assert_eq!(rt.take_vol_hud(), Some(62));
        assert_eq!(rt.take_vol_hud(), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_runtime_voice_handoff_runs_agent_and_emits_speak() {
        let dir = std::env::temp_dir().join(format!("baize-voice-ho-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let voice_dir = dir.join("voice");
        fs::create_dir_all(&voice_dir).unwrap();
        let sock = dir.join("agent.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let srv = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            reader.read_line(&mut line).unwrap();
            let _ = writeln!(
                stream,
                r#"{{"jsonrpc":"2.0","method":"agent/event","params":{{"event":"chunk","text":"你好主人"}}}}"#
            );
            let _ = writeln!(
                stream,
                r#"{{"jsonrpc":"2.0","id":1,"result":{{"reply":"你好主人","ui_reloaded":false}}}}"#
            );
        });

        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            sock.clone(),
            dir.join("warn"),
            voice_dir.clone(),
        );
        fs::write(voice_dir.join("heard"), r#"{"seq":1,"text":"帮我查一下今天日程"}"#).unwrap();
        assert!(rt.poll());
        assert!(rt.take_screen_wake());

        let deadline = Instant::now() + Duration::from_secs(3);
        let mut spoken = String::new();
        while Instant::now() < deadline {
            let _ = rt.poll();
            if let Ok(s) = fs::read_to_string(voice_dir.join("speak")) {
                spoken = s;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(spoken, "你好主人");
        srv.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }
}
