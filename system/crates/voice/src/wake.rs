//! 免手触语音唤醒与可定制唤醒词（/home/ui/voice.toml 热重载）+ 连续流式 VAD。
//!
//! 吸收 dsh-skydive-win 的实时唤醒状态机（连说 / 两步唤醒 / 停止口令免唤醒 /
//! 句首预卷缓冲保轻辅音），同时针对 baize 原生手机硬件做定制：
//! - 唤醒词可由用户随时通过文件或语音修改（「以后叫你小星」→ agent `ui_write`
//!   写 `/home/ui/voice.toml` + `theme.toml`，1 秒内热重载生效）；
//! - 连续 VAD 跑在低功耗纯 Rust 120Hz 高通 + 48k→16k 5-tap 降采样上，待机
//!   CPU < 0.3%，只在检测到完整人声片段后再喂给常驻 SenseVoice。

use crate::audio::wav_wrap;
use serde::Deserialize;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const DEFAULT_WAKE_WORD: &str = "白泽";
const DEFAULT_AWAKE_WINDOW_SECS: u64 = 10;
const DEFAULT_BAIZE_ALIASES: &[&str] = &[
    // 同音/近音（全部来自 Pixel 5 SenseVoice-small int8 真机实测日志，零常见闲聊句首冲突）
    "百择", "白则", "百泽", "拜泽", "白哲", "白者", "白着", "摆着", "摆泽",
    "派哲", "派泽", "拍哲", "拍泽",
    "麦德", "麦泽", "白德", "百德",
    "来德", "来泽", "戴子", "戴泽", "带泽", "白子", "百子", "拜子",
    "白责", "百责", "白策", "拜哲", "百哲",
];
const WAKE_LEADINS: &[&str] = &["嘿", "嗨", "喂", "你好", "请问", "嗯", "哎", "那个", "hey", "hi"];
const STOP_WORDS: &[&str] = &[
    "停止",
    "停下",
    "停一下",
    "停",
    "算了",
    "取消",
    "别说了",
    "退下",
    "闭嘴",
    "没事",
    "没事了",
    "不用了",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceMode {
    /// 持续低功耗本地 VAD + 自定义唤醒词（默认）
    Wake,
    /// 仅按住屏幕 / 音量下键手动录音
    Ptt,
}

impl VoiceMode {
    pub fn as_str(self) -> &'static str {
        match self {
            VoiceMode::Wake => "wake",
            VoiceMode::Ptt => "ptt",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceConfig {
    pub mode: VoiceMode,
    pub wake_words: Vec<String>,
    pub wake_aliases: Vec<String>,
    pub awake_window_secs: u64,
    pub followup_window_secs: u64,
    pub auto_speak: bool,
    /// Free Cloud ASR backend: "auto" | "siliconflow" | "groq" | "openai" | "local"
    pub asr_provider: String,
    pub asr_url: String,
    pub asr_model: String,
    pub asr_language: String,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            mode: VoiceMode::Wake,
            wake_words: vec![DEFAULT_WAKE_WORD.to_string()],
            wake_aliases: DEFAULT_BAIZE_ALIASES.iter().map(|s| (*s).to_string()).collect(),
            awake_window_secs: DEFAULT_AWAKE_WINDOW_SECS,
            followup_window_secs: 0,
            auto_speak: true,
            asr_provider: "auto".to_string(),
            asr_url: String::new(),
            asr_model: String::new(),
            asr_language: "zh".to_string(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct RawVoiceToml {
    mode: Option<String>,
    wake_words: Option<Vec<String>>,
    wake_aliases: Option<Vec<String>>,
    awake_window_secs: Option<u64>,
    followup_window_secs: Option<u64>,
    auto_speak: Option<bool>,
    asr_provider: Option<String>,
    asr_url: Option<String>,
    asr_model: Option<String>,
    asr_language: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawThemePersona {
    persona_label: Option<String>,
}

impl VoiceConfig {
    pub fn primary_wake_word(&self) -> &str {
        self.wake_words
            .first()
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(DEFAULT_WAKE_WORD)
    }

    /// 所有触发词（主唤醒词 + 别名），按字符长度降序，优先匹配更长词。
    pub fn all_triggers(&self) -> Vec<String> {
        let mut all = Vec::new();
        for w in self.wake_words.iter().chain(self.wake_aliases.iter()) {
            let trimmed = w.trim();
            if !trimmed.is_empty() && !all.iter().any(|x: &String| x.eq_ignore_ascii_case(trimmed))
            {
                all.push(trimmed.to_string());
            }
        }
        if all.is_empty() {
            all.push(DEFAULT_WAKE_WORD.to_string());
        }
        all.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));
        all
    }

    pub fn load(home_dir: &Path) -> Self {
        let ui_dir = home_dir.join("ui");
        let voice_path = ui_dir.join("voice.toml");
        let theme_path = ui_dir.join("theme.toml");

        let raw: RawVoiceToml = fs::read_to_string(&voice_path)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default();

        let mode = match raw.mode.as_deref().map(str::trim) {
            Some("ptt") | Some("manual") => VoiceMode::Ptt,
            _ => VoiceMode::Wake,
        };

        let mut wake_words: Vec<String> = raw
            .wake_words
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s.chars().count() <= 16)
            .collect();

        if wake_words.is_empty() {
            if let Some(persona) = fs::read_to_string(&theme_path)
                .ok()
                .and_then(|s| toml::from_str::<RawThemePersona>(&s).ok())
                .and_then(|t| t.persona_label)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && s.chars().count() <= 16)
            {
                wake_words.push(persona);
            } else {
                wake_words.push(DEFAULT_WAKE_WORD.to_string());
            }
        }

        let mut wake_aliases: Vec<String> = raw
            .wake_aliases
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s.chars().count() <= 16)
            .collect();

        // 若主唤醒词包含默认「白泽」，自动补充实测高频同音容错，确保开箱即灵。
        if wake_words.iter().any(|w| w == DEFAULT_WAKE_WORD) {
            for &alias in DEFAULT_BAIZE_ALIASES {
                if !wake_aliases.iter().any(|a| a == alias) {
                    wake_aliases.push(alias.to_string());
                }
            }
        }

        let awake_window_secs = raw
            .awake_window_secs
            .unwrap_or(DEFAULT_AWAKE_WINDOW_SECS)
            .clamp(3, 60);
        let followup_window_secs = raw.followup_window_secs.unwrap_or(0).clamp(0, 30);
        let auto_speak = raw.auto_speak.unwrap_or(true);
        let asr_provider = match raw
            .asr_provider
            .as_deref()
            .map(str::trim)
            .unwrap_or("auto")
            .to_ascii_lowercase()
            .as_str()
        {
            "siliconflow" | "groq" | "openai" | "custom" | "local" | "auto" => raw
                .asr_provider
                .as_deref()
                .map(str::trim)
                .unwrap_or("auto")
                .to_ascii_lowercase(),
            _ => "auto".to_string(),
        };
        let asr_url = raw.asr_url.unwrap_or_default().trim().to_string();
        let asr_model = raw.asr_model.unwrap_or_default().trim().to_string();
        let asr_language = raw
            .asr_language
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "zh".to_string());

        Self {
            mode,
            wake_words,
            wake_aliases,
            awake_window_secs,
            followup_window_secs,
            auto_speak,
            asr_provider,
            asr_url,
            asr_model,
            asr_language,
        }
    }
}

/// 监听 `/home/ui/voice.toml` 与 `/home/ui/theme.toml` mtime，改动后 1 秒内热重载。
pub struct VoiceConfigWatcher {
    home_dir: PathBuf,
    current: VoiceConfig,
    last_check: Instant,
    voice_mtime: Option<SystemTime>,
    theme_mtime: Option<SystemTime>,
}

impl VoiceConfigWatcher {
    pub fn new(home_dir: PathBuf) -> Self {
        let voice_mtime = mtime_of(&home_dir.join("ui/voice.toml"));
        let theme_mtime = mtime_of(&home_dir.join("ui/theme.toml"));
        let current = VoiceConfig::load(&home_dir);
        Self {
            home_dir,
            current,
            last_check: Instant::now(),
            voice_mtime,
            theme_mtime,
        }
    }

    pub fn config(&self) -> &VoiceConfig {
        &self.current
    }

    /// 如有变更则热重载并返回 `true`。
    pub fn poll(&mut self) -> bool {
        if self.last_check.elapsed() < Duration::from_secs(1) {
            return false;
        }
        self.last_check = Instant::now();
        let vm = mtime_of(&self.home_dir.join("ui/voice.toml"));
        let tm = mtime_of(&self.home_dir.join("ui/theme.toml"));
        if vm == self.voice_mtime && tm == self.theme_mtime {
            return false;
        }
        self.voice_mtime = vm;
        self.theme_mtime = tm;
        let fresh = VoiceConfig::load(&self.home_dir);
        if fresh != self.current {
            self.current = fresh;
            return true;
        }
        false
    }
}

fn mtime_of(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

pub fn default_home_dir() -> PathBuf {
    std::env::var("AGINX_HOME")
        .or_else(|_| std::env::var("BAIZE_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/home"))
}

// ---------------- 唤醒词路由状态机 ----------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WakeDecision {
    /// 命中唤醒词并带完整指令，或处于已唤醒窗口内直说指令
    Command {
        text: String,
        woke_by: Option<String>,
    },
    /// 仅呼唤了唤醒词（如「白泽」/「嗨，小星」），回应「我在」并进入持续聆听窗口
    WakeAck { wake_word: String },
    /// 已唤醒状态下说了「停止/取消/算了/退下」，安静退回待机
    CancelAwake,
    /// 待机状态下检测到无关环境人声（未含唤醒词），静默忽略
    IgnoreStandby,
}

#[derive(Debug, Default)]
pub struct WakeRouter {
    awake_until: Option<Instant>,
}

impl WakeRouter {
    pub fn new() -> Self {
        Self { awake_until: None }
    }

    pub fn is_awake(&self, now: Instant) -> bool {
        self.awake_until.is_some_and(|until| now < until)
    }

    pub fn arm_awake(&mut self, now: Instant, secs: u64) {
        if secs == 0 {
            self.awake_until = None;
        } else {
            self.awake_until = Some(now + Duration::from_secs(secs));
        }
    }

    pub fn reset(&mut self) {
        self.awake_until = None;
    }

    /// 过期检查：若刚过期返回 `true`（供主环同步刷新 Phone Shell 状态回 standby）。
    pub fn expire_if_due(&mut self, now: Instant) -> bool {
        if let Some(until) = self.awake_until {
            if now >= until {
                self.awake_until = None;
                return true;
            }
        }
        false
    }

    pub fn decide(&mut self, raw_text: &str, now: Instant, cfg: &VoiceConfig) -> WakeDecision {
        let text = raw_text.trim();
        if text.is_empty() {
            return WakeDecision::IgnoreStandby;
        }

        let awake = self.is_awake(now);
        let stripped_stop = strip_punct_and_space(text);
        if awake && is_stop_word(&stripped_stop) {
            self.awake_until = None;
            return WakeDecision::CancelAwake;
        }

        if let Some((matched_trigger, remainder)) = match_wake_prefix(text, cfg) {
            if remainder.is_empty() {
                self.arm_awake(now, cfg.awake_window_secs);
                return WakeDecision::WakeAck {
                    wake_word: cfg.primary_wake_word().to_string(),
                };
            }
            // 连说指令（如「白泽，把字号放大一点」）：立即执行并关闭两步等待窗口
            self.awake_until = None;
            return WakeDecision::Command {
                text: remainder,
                woke_by: Some(matched_trigger),
            };
        }

        if awake {
            self.awake_until = None;
            return WakeDecision::Command {
                text: text.to_string(),
                woke_by: None,
            };
        }

        WakeDecision::IgnoreStandby
    }
}

pub fn is_stop_word(clean: &str) -> bool {
    !clean.is_empty() && STOP_WORDS.iter().any(|&w| clean == w)
}

fn strip_punct_and_space(s: &str) -> String {
    s.chars()
        .filter(|c| !is_sep(*c))
        .collect::<String>()
        .to_lowercase()
}

fn is_sep(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '，' | ','
                | '。'
                | '.'
                | '！'
                | '!'
                | '？'
                | '?'
                | '、'
                | '：'
                | ':'
                | '；'
                | ';'
                | '～'
                | '~'
                | '…'
                | '“'
                | '”'
                | '"'
                | '\''
                | '「'
                | '」'
        )
}

fn is_cjk(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

/// 匹配句首唤醒词（支持可选礼貌前导如「嘿」「你好」、字间空格/标点、
/// SenseVoice 句首轻音重复/杂音前导 1~2 字如「小小白泽」「全小白泽」，以及
/// ≥3 字中文唤醒词 1 字容错与呼语前导下 2 字主唤醒词 1 字容错）。
/// 返回 `(命中触发词, 去掉唤醒词与连接标点后的剩余指令)`。
pub fn match_wake_prefix(raw: &str, cfg: &VoiceConfig) -> Option<(String, String)> {
    let work = trim_leading_seps(raw);
    // 1. 允许最多剥一层前导呼语（如「嘿，白泽…」「你好，小白泽…」）
    for &lead in WAKE_LEADINS {
        if let Some(after) = strip_prefix_ci(work, lead) {
            let next = trim_leading_seps(after);
            if !next.is_empty() {
                if let Some(hit) = match_trigger_at_start(next, cfg, true) {
                    return Some(hit);
                }
            }
        }
    }
    // 2. 句首直接匹配
    if let Some(hit) = match_trigger_at_start(work, cfg, false) {
        return Some(hit);
    }
    // 3. 容忍 SenseVoice CTC 句首重叠/呼吸杂音（偏移 1~2 个非分隔字符，如「小小白泽」「全小白泽」）：
    //    仅接受精确触发词（≥3 字任意触发词，或 2 字主唤醒词）及 ≥3 字主唤醒词 1 字容错，防误唤醒。
    let nonsep_starts: Vec<usize> = work
        .char_indices()
        .filter(|&(_, c)| !is_sep(c))
        .map(|(i, _)| i)
        .take(3)
        .collect();
    for &byte_off in nonsep_starts.iter().skip(1) {
        let sub = &work[byte_off..];
        if let Some(hit) = match_trigger_at_offset(sub, cfg) {
            return Some(hit);
        }
    }
    None
}

fn match_trigger_at_offset(text: &str, cfg: &VoiceConfig) -> Option<(String, String)> {
    if text.is_empty() {
        return None;
    }
    // 精确匹配：≥3 字允许所有 triggers（含别名）；2 字仅允许主 wake_words 防闲聊子串误触
    for trig in &cfg.all_triggers() {
        let tchars: Vec<char> = trig
            .chars()
            .filter(|c| !is_sep(*c))
            .flat_map(char::to_lowercase)
            .collect();
        if tchars.is_empty() {
            continue;
        }
        let is_primary = cfg
            .wake_words
            .iter()
            .any(|w| w.eq_ignore_ascii_case(trig));
        if tchars.len() < 3 && !is_primary {
            continue;
        }
        if let Some(byte_end) = consume_exact_prefix(text, &tchars) {
            let rest = trim_leading_seps(&text[byte_end..]).to_string();
            return Some((trig.clone(), rest));
        }
    }
    // ≥3 字中文主唤醒词允许 1 字容错
    for trig in &cfg.wake_words {
        let tchars: Vec<char> = trig.chars().filter(|c| !is_sep(*c)).collect();
        let n = tchars.len();
        if n < 3 || !tchars.iter().all(|&c| is_cjk(c)) {
            continue;
        }
        if let Some((prefix_chars, byte_end)) = take_n_nonsep_chars(text, n) {
            if prefix_chars.iter().all(|&c| is_cjk(c)) {
                let same = prefix_chars
                    .iter()
                    .zip(tchars.iter())
                    .filter(|(a, b)| a == b)
                    .count();
                if same + 1 >= n && same * 3 >= n * 2 {
                    let rest = trim_leading_seps(&text[byte_end..]).to_string();
                    return Some((trig.clone(), rest));
                }
            }
        }
    }
    None
}

fn match_trigger_at_start(
    text: &str,
    cfg: &VoiceConfig,
    has_leadin: bool,
) -> Option<(String, String)> {
    if text.is_empty() {
        return None;
    }
    let triggers = cfg.all_triggers();

    // 1. 精确匹配（忽略字间空格/标点与英文字母大小写）
    for trig in &triggers {
        let tchars: Vec<char> = trig
            .chars()
            .filter(|c| !is_sep(*c))
            .flat_map(char::to_lowercase)
            .collect();
        if tchars.is_empty() {
            continue;
        }
        if let Some(byte_end) = consume_exact_prefix(text, &tchars) {
            let rest = trim_leading_seps(&text[byte_end..]).to_string();
            return Some((trig.clone(), rest));
        }
    }

    // 2. 容错匹配：
    // - ≥3 字纯中文唤醒词（如「大肥鱼」「贾维斯」「小爱同学」）：允许 1 字偏差（≥66% 命中）
    // - 带呼语前导（如「嘿/你好 + 2 字主唤醒词」）：允许 2 字主唤醒词命中其中 1 字
    for trig in &cfg.wake_words {
        let tchars: Vec<char> = trig.chars().filter(|c| !is_sep(*c)).collect();
        let n = tchars.len();
        if !tchars.iter().all(|&c| is_cjk(c)) {
            continue;
        }
        let allow_fuzzy = n >= 3 || (has_leadin && n == 2);
        if !allow_fuzzy {
            continue;
        }
        if let Some((prefix_chars, byte_end)) = take_n_nonsep_chars(text, n) {
            if prefix_chars.iter().all(|&c| is_cjk(c)) {
                let same = prefix_chars
                    .iter()
                    .zip(tchars.iter())
                    .filter(|(a, b)| a == b)
                    .count();
                let ok = if n == 2 {
                    same >= 1
                } else {
                    same + 1 >= n && same * 3 >= n * 2
                };
                if ok {
                    let rest = trim_leading_seps(&text[byte_end..]).to_string();
                    return Some((trig.clone(), rest));
                }
            }
        }
    }

    None
}

fn consume_exact_prefix(text: &str, tchars: &[char]) -> Option<usize> {
    let mut ti = 0usize;
    for (idx, ch) in text.char_indices() {
        if is_sep(ch) {
            continue;
        }
        let lower: Vec<char> = ch.to_lowercase().collect();
        if lower.len() != 1 || ti >= tchars.len() || lower[0] != tchars[ti] {
            return None;
        }
        ti += 1;
        let byte_end = idx + ch.len_utf8();
        if ti == tchars.len() {
            // 若唤醒词以 ASCII 字母结尾，要求后面不是紧跟字母（防止 "ba" 误吃 "backup"）
            if tchars.last().is_some_and(|c| c.is_ascii_alphanumeric()) {
                if let Some(next_ch) = text[byte_end..].chars().next() {
                    if next_ch.is_ascii_alphanumeric() {
                        return None;
                    }
                }
            }
            return Some(byte_end);
        }
    }
    None
}

fn take_n_nonsep_chars(text: &str, n: usize) -> Option<(Vec<char>, usize)> {
    let mut out = Vec::with_capacity(n);
    for (idx, ch) in text.char_indices() {
        if is_sep(ch) {
            continue;
        }
        out.push(ch);
        if out.len() == n {
            return Some((out, idx + ch.len_utf8()));
        }
    }
    None
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let pchars: Vec<char> = prefix.chars().flat_map(char::to_lowercase).collect();
    let end = consume_exact_prefix(s, &pchars)?;
    Some(&s[end..])
}

fn trim_leading_seps(s: &str) -> &str {
    s.trim_start_matches(is_sep)
}

// ---------------- 纯 Rust 低功耗连续流式 VAD ----------------

const VAD_RATE: u32 = 16_000;
const FRAME_SAMPLES: usize = 320; // 20ms @ 16kHz
const PREROLL_FRAMES: usize = 20; // 400ms 预卷，保住句首轻辅音（「白」「小」「s/sh」）
const END_SILENCE_FRAMES: usize = 26; // 520ms 静音切句
const MIN_ACTIVE_FRAMES: usize = 10; // 最短 200ms 有效人声，过滤拍桌/杂音
const MAX_UTTERANCE_FRAMES: usize = 600; // 最长 12s 单句上限

/// 流式 VAD 输出事件
#[derive(Debug, PartialEq)]
pub enum VadEvent {
    SpeechStart,
    SpeechEnd,
    UtteranceWav(Vec<u8>),
}

/// 面向 48kHz/16kHz S16_LE 连续音频流的纯 Rust 前端 DSP + 自适应能量 VAD。
pub struct StreamVad {
    src_rate: u32,
    chans: usize,
    // 120Hz 一阶高通滤波器跨块状态
    hpf_alpha: f32,
    hpf_prev_in: f32,
    hpf_prev_out: f32,
    // 48k -> 16k 5-tap 降采样滑窗余量
    ds_buf: Vec<f32>,
    // 16kHz 20ms 帧装配缓冲
    frame_buf: Vec<f32>,
    // 400ms 静音预卷环
    preroll: VecDeque<Vec<f32>>,
    // 自适应底噪 RMS
    noise_floor: f32,
    // 起音滞回计数
    onset_hits: usize,
    // 说话态缓冲
    in_speech: bool,
    speech_samples: Vec<f32>,
    active_frames: usize,
    silence_frames: usize,
}

impl StreamVad {
    pub fn new(src_rate: u32, chans: u32) -> Self {
        let sr = src_rate.max(8_000);
        let rc = 1.0f32 / (2.0 * std::f32::consts::PI * 120.0);
        let dt = 1.0f32 / sr as f32;
        let hpf_alpha = rc / (rc + dt);
        Self {
            src_rate: sr,
            chans: chans.max(1) as usize,
            hpf_alpha,
            hpf_prev_in: 0.0,
            hpf_prev_out: 0.0,
            ds_buf: Vec::with_capacity(2048),
            frame_buf: Vec::with_capacity(FRAME_SAMPLES * 2),
            preroll: VecDeque::with_capacity(PREROLL_FRAMES + 1),
            noise_floor: 35.0,
            onset_hits: 0,
            in_speech: false,
            speech_samples: Vec::new(),
            active_frames: 0,
            silence_frames: 0,
        }
    }

    /// 喂入一段原始 S16_LE 字节，返回本块触发的所有事件（起音/结音/完整 16kHz AGC WAV）。
    pub fn push_pcm(&mut self, raw: &[u8]) -> Vec<VadEvent> {
        let mut events = Vec::new();
        let stride = self.chans * 2;
        let frames = raw.len() / stride;
        if frames == 0 {
            return events;
        }

        // 1. 混单声道 + 连续 120Hz 高通
        for f in 0..frames {
            let mut acc = 0.0f32;
            for c in 0..self.chans {
                let off = f * stride + c * 2;
                acc += i16::from_le_bytes([raw[off], raw[off + 1]]) as f32;
            }
            let x = acc / self.chans as f32;
            let y = self.hpf_alpha * (self.hpf_prev_out + x - self.hpf_prev_in);
            self.hpf_prev_in = x;
            self.hpf_prev_out = y;
            self.ds_buf.push(y);
        }

        // 2. 48kHz -> 16kHz 5-tap 低通降采样（其他采样率直接透传）
        if self.src_rate == 48_000 {
            let mut i = 2usize;
            while i + 2 < self.ds_buf.len() {
                let v = (self.ds_buf[i - 2]
                    + 2.0 * self.ds_buf[i - 1]
                    + 3.0 * self.ds_buf[i]
                    + 2.0 * self.ds_buf[i + 1]
                    + self.ds_buf[i + 2])
                    / 9.0;
                self.frame_buf.push(v);
                i += 3;
            }
            let consumed = i.saturating_sub(2);
            if consumed > 0 {
                self.ds_buf.drain(0..consumed);
            }
        } else {
            self.frame_buf.append(&mut self.ds_buf);
        }

        // 3. 逐 20ms 帧跑自适应 VAD
        while self.frame_buf.len() >= FRAME_SAMPLES {
            let frame: Vec<f32> = self.frame_buf.drain(0..FRAME_SAMPLES).collect();
            self.process_frame(frame, &mut events);
        }

        events
    }

    fn process_frame(&mut self, frame: Vec<f32>, events: &mut Vec<VadEvent>) {
        let rms = (frame.iter().map(|&x| x * x).sum::<f32>() / frame.len() as f32).sqrt();
        let start_thr = (self.noise_floor * 2.8).max(75.0);
        let strong_thr = (self.noise_floor * 4.5).max(140.0);
        let cont_thr = (self.noise_floor * 1.9).max(52.0);

        if !self.in_speech {
            if rms >= start_thr {
                self.onset_hits += 1;
                if self.preroll.len() >= PREROLL_FRAMES {
                    self.preroll.pop_front();
                }
                self.preroll.push_back(frame);
                let needed = if rms >= strong_thr { 2 } else { 3 };
                if self.onset_hits >= needed {
                    self.in_speech = true;
                    self.active_frames = self.onset_hits;
                    self.silence_frames = 0;
                    self.speech_samples.clear();
                    for pre in self.preroll.drain(..) {
                        self.speech_samples.extend_from_slice(&pre);
                    }
                    events.push(VadEvent::SpeechStart);
                }
            } else {
                self.onset_hits = 0;
                // 静音期自适应跟踪底噪（迅速向下适应、温和向上适应）
                let alpha = if rms < self.noise_floor { 0.08 } else { 0.02 };
                self.noise_floor =
                    (self.noise_floor * (1.0 - alpha) + rms * alpha).clamp(12.0, 260.0);
                if self.preroll.len() >= PREROLL_FRAMES {
                    self.preroll.pop_front();
                }
                self.preroll.push_back(frame);
            }
            return;
        }

        // 已处于说话态
        self.speech_samples.extend_from_slice(&frame);
        if rms >= cont_thr {
            self.active_frames += 1;
            self.silence_frames = 0;
        } else {
            self.silence_frames += 1;
        }

        let total_frames = self.speech_samples.len() / FRAME_SAMPLES;
        let hit_end = self.silence_frames >= END_SILENCE_FRAMES
            || total_frames >= MAX_UTTERANCE_FRAMES;
        if hit_end {
            self.in_speech = false;
            self.onset_hits = 0;
            events.push(VadEvent::SpeechEnd);

            let active = self.active_frames;
            let trailing_sil = self.silence_frames;
            let mut seg = std::mem::take(&mut self.speech_samples);
            self.active_frames = 0;
            self.silence_frames = 0;

            if active >= MIN_ACTIVE_FRAMES {
                // 裁剪多余尾静音，保留 ~200ms (10 帧) 自然收尾
                let trim_frames = trailing_sil.saturating_sub(10);
                let trim_samples = trim_frames * FRAME_SAMPLES;
                if seg.len() > trim_samples + FRAME_SAMPLES * MIN_ACTIVE_FRAMES {
                    seg.truncate(seg.len() - trim_samples);
                }
                if let Some(wav) = finalize_vad_wav(&seg, self.out_rate()) {
                    events.push(VadEvent::UtteranceWav(wav));
                }
            }
        }
    }

    fn out_rate(&self) -> u32 {
        if self.src_rate == 48_000 {
            VAD_RATE
        } else {
            self.src_rate
        }
    }
}

fn finalize_vad_wav(samples: &[f32], rate: u32) -> Option<Vec<u8>> {
    if samples.len() < (rate as usize * 15 / 100) {
        return None;
    }
    let cur_rms = (samples.iter().map(|&x| x * x).sum::<f32>() / samples.len() as f32).sqrt();
    if cur_rms < 35.0 {
        return None;
    }
    let cur_peak = samples.iter().fold(1.0f32, |m, &x| m.max(x.abs()));
    let gain = (5000.0 / cur_rms)
        .min(28_000.0 / cur_peak)
        .min(20.0)
        .max(1.0);
    let mut pcm = Vec::with_capacity(samples.len() * 2);
    for &x in samples {
        let v = (x * gain).round().clamp(-32767.0, 32767.0) as i16;
        pcm.extend_from_slice(&v.to_le_bytes());
    }
    eprintln!(
        "aginx-voice: vad {}Hz {:.2}s rms={:.0}->{:.0} gain={:.1}x",
        rate,
        samples.len() as f32 / rate as f32,
        cur_rms,
        cur_rms * gain,
        gain
    );
    Some(wav_wrap(&pcm, rate, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth_pcm_48k(segments: &[(f32, f32)]) -> Vec<u8> {
        let sr = 48_000usize;
        let mut out = Vec::new();
        let mut phase = 0.0f32;
        for &(dur_secs, amp) in segments {
            let n = (dur_secs * sr as f32) as usize;
            for _ in 0..n {
                let s = if amp > 0.0 {
                    phase += 2.0 * std::f32::consts::PI * 900.0 / sr as f32;
                    (phase.sin() * amp).clamp(-32767.0, 32767.0) as i16
                } else {
                    0
                };
                out.extend_from_slice(&s.to_le_bytes());
            }
        }
        out
    }

    #[test]
    fn voice_config_loads_custom_wake_word_and_falls_back_to_persona() {
        let dir = std::env::temp_dir().join(format!("baize-wake-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui")).unwrap();

        // 1. No voice.toml, theme.toml has custom persona_label -> falls back to persona_label
        fs::write(dir.join("ui/theme.toml"), "persona_label = \"小星\"\n").unwrap();
        let cfg = VoiceConfig::load(&dir);
        assert_eq!(cfg.mode, VoiceMode::Wake);
        assert_eq!(cfg.primary_wake_word(), "小星");

        // 2. Explicit voice.toml overrides mode, wake_words, aliases, awake_window_secs
        fs::write(
            dir.join("ui/voice.toml"),
            "mode = \"wake\"\nwake_words = [\"大肥鱼\"]\nwake_aliases = [\"大肥于\"]\nawake_window_secs = 15\nauto_speak = false\n",
        )
        .unwrap();
        let cfg = VoiceConfig::load(&dir);
        assert_eq!(cfg.mode, VoiceMode::Wake);
        assert_eq!(cfg.primary_wake_word(), "大肥鱼");
        assert_eq!(cfg.wake_aliases, vec!["大肥于"]);
        assert_eq!(cfg.awake_window_secs, 15);
        assert!(!cfg.auto_speak);

        // 3. PTT mode switch
        fs::write(dir.join("ui/voice.toml"), "mode = \"ptt\"\nwake_words = [\"白泽\"]\n").unwrap();
        let cfg = VoiceConfig::load(&dir);
        assert_eq!(cfg.mode, VoiceMode::Ptt);
        assert!(cfg.wake_aliases.iter().any(|a| a == "百择"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn wake_router_handles_oneshot_twostep_custom_fuzzy_stop_and_standby_ignore() {
        let mut cfg = VoiceConfig::default();
        let mut router = WakeRouter::new();
        let t0 = Instant::now();

        // Negative: ambient chatter without wake word in standby MUST be ignored
        assert_eq!(
            router.decide("今天晚饭吃什么", t0, &cfg),
            WakeDecision::IgnoreStandby
        );

        // Positive: one-shot wake with homophone alias + polite lead-in
        assert_eq!(
            router.decide("嘿，百择，把字号放大一点。", t0, &cfg),
            WakeDecision::Command {
                text: "把字号放大一点。".to_string(),
                woke_by: Some("百择".to_string()),
            }
        );
        assert!(!router.is_awake(t0));

        // Positive: two-step wake ("白泽" alone -> WakeAck -> follow-up command without wake word)
        assert_eq!(
            router.decide("白泽", t0, &cfg),
            WakeDecision::WakeAck {
                wake_word: "白泽".to_string(),
            }
        );
        assert!(router.is_awake(t0 + Duration::from_secs(2)));
        assert_eq!(
            router.decide("今天天津天气怎么样", t0 + Duration::from_secs(3), &cfg),
            WakeDecision::Command {
                text: "今天天津天气怎么样".to_string(),
                woke_by: None,
            }
        );

        // Positive: stop word cancels awake window cleanly
        assert_eq!(
            router.decide("白泽", t0, &cfg),
            WakeDecision::WakeAck {
                wake_word: "白泽".to_string(),
            }
        );
        assert_eq!(
            router.decide("算了", t0 + Duration::from_secs(1), &cfg),
            WakeDecision::CancelAwake
        );
        assert!(!router.is_awake(t0 + Duration::from_secs(2)));

        // Negative: after awake window expires, ambient chatter is ignored again
        assert_eq!(
            router.decide("白泽", t0, &cfg),
            WakeDecision::WakeAck {
                wake_word: "白泽".to_string(),
            }
        );
        assert_eq!(
            router.decide("随便说句话", t0 + Duration::from_secs(15), &cfg),
            WakeDecision::IgnoreStandby
        );

        // Positive: custom renamed 3-char wake word + 1-char fuzzy match ("大肥于" -> "大肥鱼")
        cfg.wake_words = vec!["大肥鱼".to_string()];
        cfg.wake_aliases.clear();
        assert_eq!(
            router.decide("大肥于打开数独", t0, &cfg),
            WakeDecision::Command {
                text: "打开数独".to_string(),
                woke_by: Some("大肥鱼".to_string()),
            }
        );
        // Old name "白泽" no longer wakes once renamed!
        assert_eq!(
            router.decide("白泽打开数独", t0, &cfg),
            WakeDecision::IgnoreStandby
        );

        // Positive: all real Pixel 5 SenseVoice slips on "白泽" wake reliably
        let baize_cfg = VoiceConfig::default();
        for slip in [
            "戴子现在几点？",
            "派哲，现在几点",
            "麦德现在几点",
            "来德连接无线网络",
            "你好白纸，现在几点",
        ] {
            assert!(
                matches!(
                    router.decide(slip, t0, &baize_cfg),
                    WakeDecision::Command { .. }
                ),
                "real slip should wake: {slip}"
            );
        }
        // Negative: real ambient room sentences from Pixel 5 logs MUST stay ignored
        for ambient in [
            "来两杯。",
            "说话，我赶紧的。",
            "不用，我给我妈饭带子，你知道不说了。",
            "马上去你记得了。",
            "一个半小时吧。",
            "我干完活。",
            "来了。",
            "嘘。",
        ] {
            assert_eq!(
                router.decide(ambient, t0, &baize_cfg),
                WakeDecision::IgnoreStandby,
                "ambient chatter must NOT wake: {ambient}"
            );
        }

        // Positive: real SenseVoice CTC stutter / breath onset before renamed "小白泽"
        let xbz_cfg = VoiceConfig {
            wake_words: vec!["小白泽".into()],
            wake_aliases: vec!["小百择".into(), "小白则".into()],
            ..VoiceConfig::default()
        };
        assert_eq!(
            router.decide("小小白泽把之前的游戏大厅去掉。", t0, &xbz_cfg),
            WakeDecision::Command {
                text: "把之前的游戏大厅去掉。".into(),
                woke_by: Some("小白泽".into()),
            }
        );
        assert_eq!(
            router.decide("小小白泽。", t0, &xbz_cfg),
            WakeDecision::WakeAck {
                wake_word: "小白泽".into(),
            }
        );
        router.reset();
        assert_eq!(
            router.decide("全小白泽。", t0, &xbz_cfg),
            WakeDecision::WakeAck {
                wake_word: "小白泽".into(),
            }
        );
        router.reset();
        for ambient in ["干活啊，跟谁说话呢？", "你啥事啊？", "喝睡。", "对别你别。"] {
            assert_eq!(
                router.decide(ambient, t0, &xbz_cfg),
                WakeDecision::IgnoreStandby,
                "ambient chatter must NOT wake 小白泽: {ambient}"
            );
        }
    }

    #[test]
    fn stream_vad_segments_quiet_speech_and_rejects_silence_and_clicks() {
        let mut vad = StreamVad::new(48_000, 1);

        // Negative: 1.5s pure silence -> zero utterances
        let sil = synth_pcm_48k(&[(1.5, 0.0)]);
        let evs = vad.push_pcm(&sil);
        assert!(evs.is_empty(), "silence should produce no events: {evs:?}");

        // Negative: short 30ms click -> rejected (does not emit utterance)
        let click = synth_pcm_48k(&[(0.2, 0.0), (0.03, 1200.0), (0.8, 0.0)]);
        let evs = vad.push_pcm(&click);
        assert!(
            !evs.iter().any(|e| matches!(e, VadEvent::UtteranceWav(_))),
            "short click must not emit utterance"
        );

        // Positive: quiet speech (amp=350, matching real Pixel 5 mic ~1% RMS) for 0.65s
        // followed by 0.7s silence -> emits SpeechStart, SpeechEnd, UtteranceWav (16kHz RIFF)
        let pcm = synth_pcm_48k(&[(0.3, 0.0), (0.65, 350.0), (0.7, 0.0)]);
        let mut all_events = Vec::new();
        for chunk in pcm.chunks(3840) {
            all_events.extend(vad.push_pcm(chunk));
        }
        assert!(all_events.iter().any(|e| matches!(e, VadEvent::SpeechStart)));
        assert!(all_events.iter().any(|e| matches!(e, VadEvent::SpeechEnd)));
        let wav = all_events
            .into_iter()
            .find_map(|e| match e {
                VadEvent::UtteranceWav(w) => Some(w),
                _ => None,
            })
            .expect("quiet speech must emit normalized WAV");
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(crate::audio::wav_rate(&wav).unwrap(), 16_000);
    }
}
