//! 音频件（M42a）：采集（snd-cap 子进程）、WAV 封装、brain ASR/TTS HTTP、
//! 放音（snd-play 子进程）。
//!
//! brain 音频形状（2026-09-04 Mac 侧探明并实测，非文档推断）：
//! - ASR：POST /v1/chat/completions {"model":"audio", content 块
//!   {"type":"input_audio","input_audio":{"data":<b64 wav>,"format":"wav"}}}
//!   → choices[0].message.content。中文实测近完美（含"大写A小写B数字3"）。
//!   注意 type 必须是 "input_audio"；model 必须 "audio"（"asr" 会掉进严格
//!   chat 反序列化拒掉 input_audio 块）。
//! - TTS：POST {"model":"tts","messages":[user text],"audio_format":"wav",
//!   "sample_rate":48000} → {"output":{"audio":"/audio/<id>.mp3"}}（URL 后缀
//!   是假的，内容实为 WAV）→ GET 下载 → RIFF S16LE mono 48k，正是 snd-play
//!   吃的格式。voice 缺省 longxiaochun_v2（"Cherry" 会 418）。

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub use crate::asr_text::tidy_asr_text;
pub use crate::cloud_asr::{asr_backend_ready, cloud_asr, CloudAsrConfig};
pub use crate::dsp::{preprocess_for_asr, resample, wav_data_span, wav_rate, wav_wrap};
use crate::asr_text::{asr_text_ok, expand_digit_chains, split_clauses};
use crate::dsp::{dup_to_playback, is_all_zero_pcm, lowpass, pcm_has_signal};

pub const SND_CAP: &str = "/bin/snd-cap";
pub const SND_PLAY: &str = "/bin/snd-play";
pub const CAP_MAX_SECS: u32 = 30;

// ---- 机型事实（D14：唯一来源 device.toml [audio]，hwd 读，无默认）----
pub fn pcm_cap() -> &'static str {
    &hwd::load_or_exit().audio.capture_pcm
}
pub fn pcm_play() -> &'static str {
    &hwd::load_or_exit().audio.playback_pcm
}
pub fn rate() -> u32 {
    hwd::load_or_exit().audio.rate
}
pub fn chans() -> u32 {
    hwd::load_or_exit().audio.channels
}
pub fn playback_chans() -> u32 {
    hwd::load_or_exit().audio.playback_channels
}

// ---- 音量（M42e 产品面：短按音量±键调，长按音量下=PTT）----
// VOL 75 的观察收据：机身震 + 4.5-6k 破音——功放过推。改 60 起步，用户
// 键控微调。优先级：/var/lib/aginx/voice/vol（键调持久，state tar 内存活）>
// AG_VOICE_VOL env > 缺省 60。AtomicU8=0 表示未初始化（真值经 clamp_vol 恒 ≥20）。
static VOL: AtomicU8 = AtomicU8::new(0);
const VOL_FILE: &str = "/var/lib/aginx/voice/vol";
/// 地板（D14：值在 device.toml [audio] volume_min）：2026-09-03 设备收据——
/// 连续短按音量下到 0 后整机静默，连「音量0」播报都被自己的 0 音量吞掉。
/// 纯语音产品里 vol=0 等于设备失联，0-19 一律抬 20。
fn vol_min() -> u8 {
    hwd::load_or_exit().audio.volume_min as u8
}

const VOL_MAX_SAFE: i32 = 72;

fn clamp_vol(v: i32) -> u8 {
    v.clamp(vol_min() as i32, 100) as u8
}

pub fn vol() -> u8 {
    let v = VOL.load(Ordering::Relaxed);
    if v != 0 {
        return v;
    }
    let v = std::fs::read_to_string(VOL_FILE)
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .or_else(|| {
            std::env::var("AG_VOICE_VOL")
                .ok()
                .and_then(|s| s.trim().parse::<i32>().ok())
        })
        .map(clamp_vol)
        .unwrap_or(56);
    VOL.store(v, Ordering::Relaxed);
    v
}

fn vol_step_at(path: &std::path::Path, cur: u8, delta: i32, min_v: u8, max_v: u8) -> u8 {
    let next = (cur as i32 + delta).clamp(min_v as i32, max_v as i32) as u8;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, format!("{next}\n")).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
    next
}

/// Step persistent playback/TTS volume by `delta` (clamped safely within `[vol_min, 72]`
/// to prevent speaker amp distortion) and persist to `/var/lib/aginx/voice/vol`.
pub fn vol_step(delta: i32) -> u8 {
    let next = vol_step_at(
        std::path::Path::new(VOL_FILE),
        vol(),
        delta,
        vol_min(),
        VOL_MAX_SAFE as u8,
    );
    VOL.store(next, Ordering::Relaxed);
    next
}

fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .build();
    ureq::Agent::new_with_config(config)
}

pub struct Brain {
    base: String,
    key: String,
    agent: ureq::Agent,
}

/// ASR 候选词提示——词表契约（见 asr() 注释：当前 brain audio 模型无视它）。
const ASR_HINT: &str = "你听到的是一台中文设备的语音指令录音。请把听到的话原样转写成简体中文。\
    可能出现的指令词：无线、网络、连网、上网、状态、时间、几点、电池、取消、算了、\
    第一个、第二个、第三个、第四个、第五个、对、不对、是的、否、密码、大写、小写、\
    数字零到数字九、完了、删掉、退格、你在吗、帮助。";

impl Brain {
    /// key 从环境 AGINXBRAIN_API_KEY 读（aginx-svc 单元 env_file 注入）。
    pub fn from_env() -> Option<Brain> {
        let key = std::env::var("AGINXBRAIN_API_KEY").ok()?;
        let base = std::env::var("AGINXBRAIN_URL")
            .unwrap_or_else(|_| "https://brain.aginx.net".to_string());
        Some(Brain {
            base,
            key,
            agent: agent(),
        })
    }

    /// WAV 字节 → 文本
    ///
    /// 2026-09-04 设备法医收据：brain 的 audio 模型无视 system 消息（有无
    /// ASR_HINT 结果逐字相同），且对本机采集链音频一律幻听或返回空——同一
    /// 句「连接无线网络」文件直喂全对（电平 12%/高通 200Hz 都过），经扬声
    /// 器隔空进麦克风后满刻度放大也废（→「很遗憾的呃。」）。云 ASR 与未
    /// 校准的 rt5514 裸 DMIC 链不兼容；真修法是 M42d 本地 ASR 换后端。
    /// ASR_HINT 保留当词表契约，换尊重 system 的后端时直接生效。
    pub fn asr(&self, wav: &[u8]) -> Result<String, String> {
        let b64 = b64_encode(wav);
        let body = serde_json::json!({
            "model": "audio",
            "messages": [
                { "role": "system", "content": ASR_HINT },
                {
                    "role": "user",
                    "content": [{
                        "type": "input_audio",
                        "input_audio": { "data": b64, "format": "wav" }
                    }]
                }
            ]
        });
        let resp = self
            .agent
            .post(format!("{}/v1/chat/completions", self.base))
            .header("Authorization", &format!("Bearer {}", self.key))
            .header("Content-Type", "application/json")
            .send(&body.to_string())
            .map_err(|e| format!("asr post: {e}"))?;
        let status = resp.status().as_u16();
        let txt = resp
            .into_body()
            .read_to_string()
            .map_err(|e| format!("asr body: {e}"))?;
        if status != 200 {
            return Err(format!("asr http {status}: {}", &txt[..txt.len().min(200)]));
        }
        let v: serde_json::Value =
            serde_json::from_str(&txt).map_err(|e| format!("asr json: {e}"))?;
        v.pointer("/choices/0/message/content")
            .and_then(|c| c.as_str())
            .map(String::from)
            .ok_or_else(|| format!("asr no content: {}", &txt[..txt.len().min(200)]))
    }

    /// 文本 → WAV 字节（S16LE mono 48k）
    pub fn tts(&self, text: &str) -> Result<Vec<u8>, String> {
        let body = serde_json::json!({
            "model": "tts",
            "messages": [{ "role": "user", "content": text }],
            "audio_format": "wav",
            "sample_rate": rate()
        });
        let resp = self
            .agent
            .post(format!("{}/v1/chat/completions", self.base))
            .header("Authorization", &format!("Bearer {}", self.key))
            .header("Content-Type", "application/json")
            .send(&body.to_string())
            .map_err(|e| format!("tts post: {e}"))?;
        let status = resp.status().as_u16();
        let txt = resp
            .into_body()
            .read_to_string()
            .map_err(|e| format!("tts body: {e}"))?;
        if status != 200 {
            return Err(format!("tts http {status}: {}", &txt[..txt.len().min(200)]));
        }
        let v: serde_json::Value =
            serde_json::from_str(&txt).map_err(|e| format!("tts json: {e}"))?;
        let path = v
            .pointer("/output/audio")
            .and_then(|a| a.as_str())
            .ok_or_else(|| format!("tts no audio url: {}", &txt[..txt.len().min(200)]))?;
        // GET 音频（URL 是 brain 的相对路径）
        let resp = self
            .agent
            .get(&format!("{}{}", self.base, path))
            .header("Authorization", &format!("Bearer {}", self.key))
            .call()
            .map_err(|e| format!("tts fetch: {e}"))?;
        if resp.status().as_u16() != 200 {
            return Err(format!("tts fetch http {}", resp.status()));
        }
        let mut buf = Vec::new();
        resp.into_body()
            .into_reader()
            .read_to_end(&mut buf)
            .map_err(|e| format!("tts read: {e}"))?;
        if buf.len() < 44 || &buf[0..4] != b"RIFF" {
            return Err("tts not wav".into());
        }
        Ok(buf)
    }

    /// 说一句话：TTS → 拆 WAV 头 → 声道复制（quirk）→ snd-play 阻塞放完。
    /// 音长上限 = 样本数/Rate + 5s 余量，防止挂死。
    ///
    /// 声道复制不是可选的（开了 quirk 的机型）：QUIN_TDM_RX_0 后端是双通
    /// 道，mono FE 会话健康但无声（2026-09-04 收据：mono rms 26 / dft880
    /// 0.2，stereo rms 3650 / dft880 2396）。M18 的原收据也是 stereo。
    pub fn speak(&self, text: &str) -> Result<(), String> {
        let wav = self.tts(text)?;
        let (off, len) = wav_data_span(&wav)?;
        let raw = &wav[off..off + len];
        let samples = len / 2; // S16 mono in
        let out = dup_to_playback(raw);
        fs::write("/tmp/aginx-voice-tts.raw", &out).map_err(|e| format!("tts tmp: {e}"))?;
        play_stereo_blocking(samples)
    }
}

/// 放 /tmp/aginx-voice-tts.raw（48k，播放声道布局），阻塞到放完。
fn play_stereo_blocking(samples: usize) -> Result<(), String> {
    let budget = (samples / rate() as usize + 5) as u32;
    match play_stereo_spawn()? {
        None => Ok(()), // 短音频在宽限窗内已放完
        Some(mut child) => wait_limited(&mut child, budget),
    }
}

/// 起 snd-play 放 /tmp/aginx-voice-tts.raw，不阻塞：open EBUSY（上一会话
/// teardown 的尾巴，M42e 设备收据）是毫秒级退出——原地小睡重试；GRACE
/// 后仍在跑即接管成功返回 child。分句下限 4 字 ≈0.5s 音频，宽限内
/// clean 退出=真放完了（返回 None）。
fn play_stereo_spawn() -> Result<Option<Child>, String> {
    const GRACE_MS: u64 = 400;
    let mut last_err = String::new();
    for _ in 0..6 {
        let vol_s = vol().to_string();
        let rate_s = rate().to_string();
        let ch_s = playback_chans().to_string();
        let mut child = Command::new(SND_PLAY)
            .args([
                pcm_play(),
                "/tmp/aginx-voice-tts.raw",
                &rate_s,
                &ch_s,
                &vol_s,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("snd-play spawn: {e}"))?;
        let deadline = std::time::Instant::now() + Duration::from_millis(GRACE_MS);
        loop {
            match child.try_wait() {
                Ok(Some(st)) if st.success() => return Ok(None),
                Ok(Some(st)) => {
                    last_err = format!("exit {st}");
                    break; // EBUSY 等 → 小睡重试
                }
                Ok(None) if std::time::Instant::now() >= deadline => return Ok(Some(child)),
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(e) => return Err(format!("wait: {e}")),
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Err(format!("snd-play: {last_err}"))
}

// ---------------- capture ----------------

/// 起一次最长 CAP_MAX_SECS 的采集；PTT 松手时 kill，采到多少算多少。
pub fn capture_start() -> std::io::Result<Child> {
    let rate_s = rate().to_string();
    let chans_s = chans().to_string();
    Command::new(SND_CAP)
        .args([
            pcm_cap(),
            &CAP_MAX_SECS.to_string(),
            "/tmp/aginx-voice-cap.raw",
            &rate_s,
            &chans_s,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

/// 连续免手触采集流事件（由 `WakeCapture` 后台线程经 `StreamVad` 产出）。
pub enum WakeAudioEv {
    SpeechActive(bool),
    Utterance(Vec<u8>),
}

/// 免手触常驻唤醒采集器：后台运行 `snd-cap <pcm> 3600 - <rate> <chans>`，
/// 把连续 PCM 管道流送入低功耗纯 Rust `StreamVad`，只在检测到完整人声后才
/// 产出 16kHz AGC WAV。调用 `stop()` 会在 <30ms 内杀死 `snd-cap` 并回收子
/// 进程，确保 `snd-play` / PTT / 通话零 PCM 争用与零扬声器回声环路。
pub struct WakeCapture {
    stop: Arc<AtomicBool>,
    child_pid: Arc<AtomicU32>,
    rx: Receiver<WakeAudioEv>,
    handle: Option<JoinHandle<()>>,
}

impl WakeCapture {
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let child_pid = Arc::new(AtomicU32::new(0));
        let (tx, rx) = mpsc::channel();
        let stop_bg = Arc::clone(&stop);
        let pid_bg = Arc::clone(&child_pid);
        let pcm = pcm_cap().to_string();
        let sr = rate();
        let ch = chans();

        let handle = std::thread::spawn(move || {
            let rate_s = sr.to_string();
            let ch_s = ch.to_string();
            let mut vad = crate::wake::StreamVad::new(sr, ch);
            // 40ms @ 48kHz mono S16_LE = 3840 bytes；小块读保证 VAD 延迟 < 50ms
            let mut buf = vec![0u8; 3840 * ch.max(1) as usize];
            while !stop_bg.load(Ordering::SeqCst) {
                // 开机时序屏障：等待 audio-bringup 完成混音器配置与 aDSP 预热（/run/audio.ready），
                // 防止 aginx-voice 抢在混音器初始化前锁住 pcm0c 导致整小时读全零。
                if !audio_bringup_ready() {
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
                let mut child = match Command::new(SND_CAP)
                    .args([pcm.as_str(), "3600", "-", &rate_s, &ch_s])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("aginx-voice: wake snd-cap spawn: {e}");
                        std::thread::sleep(Duration::from_millis(500));
                        continue;
                    }
                };
                pid_bg.store(child.id(), Ordering::SeqCst);
                if stop_bg.load(Ordering::SeqCst) {
                    let _ = child.kill();
                    let _ = child.wait();
                    pid_bg.store(0, Ordering::SeqCst);
                    break;
                }
                let mut zero_bytes = 0usize;
                let zero_reopen_bytes = (sr as usize * ch.max(1) as usize * 2) * 5; // 5s 连续全零
                if let Some(mut out) = child.stdout.take() {
                    loop {
                        if stop_bg.load(Ordering::SeqCst) {
                            break;
                        }
                        match out.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                if is_all_zero_pcm(&buf[..n]) {
                                    zero_bytes = zero_bytes.saturating_add(n);
                                    if zero_bytes >= zero_reopen_bytes {
                                        eprintln!(
                                            "aginx-voice: wake stream all-zero for 5s (cold aDSP), reopening snd-cap"
                                        );
                                        break;
                                    }
                                    continue;
                                }
                                zero_bytes = 0;
                                for ev in vad.push_pcm(&buf[..n]) {
                                    match ev {
                                        crate::wake::VadEvent::SpeechStart => {
                                            let _ = tx.send(WakeAudioEv::SpeechActive(true));
                                        }
                                        crate::wake::VadEvent::SpeechEnd => {
                                            let _ = tx.send(WakeAudioEv::SpeechActive(false));
                                        }
                                        crate::wake::VadEvent::UtteranceWav(wav) => {
                                            let _ = tx.send(WakeAudioEv::Utterance(wav));
                                        }
                                    }
                                }
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                            Err(_) => break,
                        }
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
                pid_bg.store(0, Ordering::SeqCst);
                if !stop_bg.load(Ordering::SeqCst) {
                    // snd-cap 意外退出、EBUSY 或冷启动全零流，短暂停顿后自动重连
                    vad = crate::wake::StreamVad::new(sr, ch);
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        });

        Self {
            stop,
            child_pid,
            rx,
            handle: Some(handle),
        }
    }

    pub fn try_recv(&self) -> Option<WakeAudioEv> {
        self.rx.try_recv().ok()
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let pid = self.child_pid.load(Ordering::SeqCst);
        if pid > 0 {
            unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for WakeCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let pid = self.child_pid.load(Ordering::SeqCst);
        if pid > 0 {
            unsafe { libc::kill(pid as i32, libc::SIGKILL) };
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// 开机前 120s 若机型带 `/etc/init.d/audio-bringup`，必须等其写完 `/run/audio.ready`
/// （混音器 + aDSP 预热全部完成后）才开连续麦；超过 120s 或无此脚本则直接放行。
fn audio_bringup_ready() -> bool {
    if std::path::Path::new("/run/audio.ready").exists() {
        return true;
    }
    if !std::path::Path::new("/etc/init.d/audio-bringup").exists() {
        return true;
    }
    let up = std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()))
        .unwrap_or(f64::MAX);
    up >= 120.0
}

/// 读采集产物并做语音前端 DSP 预处理后封 16kHz mono WAV：
/// 切首 45ms 按屏咚声 → 去直流 + 120Hz 高通 → 48k→16k 低通降采样 →
/// 头尾静音裁剪 → 目标电平 15% RMS 自适应增益（AGC，解决裸 DMIC 仅 1% RMS 过小导致的吞字/幻听）。
/// 过短（<0.12s）或底噪静音返回 None。
pub fn capture_take() -> Option<Vec<u8>> {
    let raw = fs::read("/tmp/aginx-voice-cap.raw").ok()?;
    let raw = &raw[..raw.len() - raw.len() % 2]; // 整样本截齐
    if raw.len() < (rate() as usize / 10) * 2 {
        return None;
    }
    if !pcm_has_signal(raw) {
        return None;
    }
    let (clean, out_rate) = preprocess_for_asr(raw, rate(), chans())?;
    Some(wav_wrap(&clean, out_rate, 1))
}

// ---------------- 本地后端（M42d：aginx-asr/aginx-tts bionic-static 子进程）----------------

pub const AG_ASR: &str = "/var/bin/aginx-asr";
pub const AG_TTS: &str = "/var/bin/aginx-tts";
pub const ASR_MODEL_DIR: &str = "/var/models/asr";
// vits(melo) 是产品嘴（aginx-tts 默认 KIND 同此）：kokoro 的 zh 前端整词吞
// Latin——OCR 念读「AginxOS/TEL」无声的根因（2026-09-04 用户收据）。
pub const TTS_MODEL_DIR: &str = "/var/models/tts/vits-melo-tts-zh_en";

/// 本地嘴（TTS）是否在位。
pub fn local_tts_ready() -> bool {
    std::path::Path::new(AG_TTS).exists() && std::path::Path::new(TTS_MODEL_DIR).exists()
}

/// 本地耳（SenseVoice ASR）是否在位。
pub fn local_asr_ready() -> bool {
    std::path::Path::new(AG_ASR).exists() && std::path::Path::new(ASR_MODEL_DIR).exists()
}

/// 本地嘴耳是否均在位（保留旧名供兼容调用）。
pub fn local_voice_ready() -> bool {
    local_tts_ready() && local_asr_ready()
}

/// 钉推理子进程到大核（拓扑来自 device.toml [affinity] big_cores——A76 大
/// 核档；不钉则调度器会把两个推理线程摊上小核——实测同一句 11.5s vs
/// 8.7s，M42e）。pre_exec 里只能做 async-signal-safe 的调用；
/// sched_setaffinity 是裸系统调用零 malloc，安全（cores Vec 在闭包外构建，
/// 闭包内只读遍历）。钉不上（拓扑不符/host 测试）就随它跑，不算错。
#[cfg(all(target_os = "linux", not(test)))]
fn pin_big_cores(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    let cores = hwd::load_or_exit().affinity.big_cores.clone();
    if cores.is_empty() {
        return;
    }
    unsafe {
        cmd.pre_exec(move || {
            let mut set: libc::cpu_set_t = std::mem::zeroed();
            libc::CPU_ZERO(&mut set);
            for &c in &cores {
                libc::CPU_SET(c as usize, &mut set);
            }
            libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set);
            Ok(())
        });
    }
}
#[cfg(any(not(target_os = "linux"), test))]
fn pin_big_cores(_cmd: &mut Command) {}

// ---------------- 常驻本地后端（M42e：摊模型加载）----------------
// 一次性调用每次重付装载：aginx-tts ~3.8s、aginx-asr ~2s（cpufreq 拉满后实测，
// HARDWARE.md M42e）——短句延迟的大头是装载不是推理。--serve 进程在
// daemon 生命周期里只加载一次：stdin 一行一个请求，stdout 一行
// "OK ..." / "ERR ..."。任何失败清空常驻、当次落回一次性老路径。
// --say 一次性入口也走这里：起服务→一句→进程退出（stdin EOF 子进程自退），
// 代价与老路径相同，代码单路径。

/// 固定 wav 落点：daemon 与 --say 各有自己的 server 实例，写同一路径。
/// 并发跑两个入口理论上互踩这个文件——调试面小概率可忍，产品面只有 daemon。
const TTS_WAV: &str = "/tmp/aginx-voice-tts.wav";
const HEAR_WAV: &str = "/tmp/aginx-voice-hear.wav";

struct VoiceServer {
    child: Child,
    stdin: ChildStdin,
    reader: BufReader<std::process::ChildStdout>,
    last_used: Instant,
}

impl VoiceServer {
    fn spawn(bin: &str, args: &[&str]) -> Result<VoiceServer, String> {
        let mut cmd = Command::new(bin);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()); // sherpa 初始化告警没人读会塞满管道
        pin_big_cores(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| format!("spawn {bin}: {e}"))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let reader = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        Ok(VoiceServer {
            child,
            stdin,
            reader,
            last_used: Instant::now(),
        })
    }

    /// 一行请求一行应答；poll 等应答行可读（挂死的子进程不能拖死 daemon
    /// 主环）。首请求若赶上 spawn 后的模型装载，等的就是装载+推理，预算
    /// 给足。
    fn roundtrip(&mut self, req: &str, timeout: Duration) -> Result<String, String> {
        use std::os::fd::AsRawFd;
        self.last_used = Instant::now();
        writeln!(self.stdin, "{req}").map_err(|e| format!("write: {e}"))?;
        self.stdin.flush().map_err(|e| format!("flush: {e}"))?;
        let mut pfd = libc::pollfd {
            fd: self.reader.get_ref().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut pfd, 1, timeout.as_millis() as i32) };
        if rc < 0 {
            return Err(format!("poll: {}", std::io::Error::last_os_error()));
        }
        if rc == 0 {
            return Err("timeout".into());
        }
        let mut line = String::new();
        let n = self
            .reader
            .read_line(&mut line)
            .map_err(|e| format!("read: {e}"))?;
        if n == 0 {
            return Err("eof".into()); // server 死了
        }
        self.last_used = Instant::now();
        Ok(line.trim_end().to_string())
    }

    fn is_idle(&self, now: Instant, ttl: Duration) -> bool {
        now.saturating_duration_since(self.last_used) >= ttl
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for VoiceServer {
    fn drop(&mut self) {
        self.kill();
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner()) // 中毒不拖死 daemon
}

fn tts_server() -> &'static Mutex<Option<VoiceServer>> {
    static S: OnceLock<Mutex<Option<VoiceServer>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

fn asr_server() -> &'static Mutex<Option<VoiceServer>> {
    static S: OnceLock<Mutex<Option<VoiceServer>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

/// Decide whether local `aginx-asr --serve` (~310 MB RSS) should stay pre-warmed at boot:
/// only when continuous wake-word mode is active OR no cloud ASR backend is configured.
/// In PTT mode with cloud ASR available, local ASR stays lazy and spawns on-demand on offline fallback.
pub fn should_warm_local_asr(
    cfg: &crate::wake::VoiceConfig,
    has_cloud_asr: bool,
    local_asr_installed: bool,
) -> bool {
    local_asr_installed && (cfg.mode == crate::wake::VoiceMode::Wake || !has_cloud_asr)
}

/// Decide whether local `aginx-tts --serve` (~285 MB RSS) should stay pre-warmed at boot:
/// only when `auto_speak` is explicitly enabled; otherwise lazy-spawn on explicit speak requests.
pub fn should_warm_local_tts(cfg: &crate::wake::VoiceConfig, local_tts_installed: bool) -> bool {
    local_tts_installed && cfg.auto_speak
}

/// Pre-warm local `aginx-asr --serve` in the background (non-blocking).
pub fn warm_local_asr() {
    let mut slot = lock(asr_server());
    if slot.is_none() {
        *slot = VoiceServer::spawn(AG_ASR, &["--serve"]).ok();
    }
}

/// Pre-warm local `aginx-tts --serve` in the background (non-blocking).
pub fn warm_local_tts() {
    let mut slot = lock(tts_server());
    if slot.is_none() {
        *slot = VoiceServer::spawn(AG_TTS, &["--serve", TTS_WAV]).ok();
    }
}

/// Immediately terminate any resident `aginx-asr --serve` to reclaim ~310 MB RSS.
pub fn stop_local_asr() -> bool {
    let mut slot = lock(asr_server());
    slot.take().is_some()
}

/// Immediately terminate any resident `aginx-tts --serve` to reclaim ~285 MB RSS.
pub fn stop_local_tts() -> bool {
    let mut slot = lock(tts_server());
    slot.take().is_some()
}

fn reap_slot_if_idle(slot: &mut Option<VoiceServer>, now: Instant, ttl: Option<Duration>) -> bool {
    let Some(ttl) = ttl else {
        return false;
    };
    if slot.as_ref().is_some_and(|s| s.is_idle(now, ttl)) {
        let _ = slot.take(); // Drop kills & reaps child cleanly
        return true;
    }
    false
}

/// Reap idle lazy-spawned local ASR/TTS daemons after `ttl` of inactivity.
/// Passing `None` keeps that daemon resident (e.g. `Wake` mode or `auto_speak = true`).
/// Returns `(reaped_asr, reaped_tts)`.
pub fn reap_idle_local_voice(
    asr_idle_ttl: Option<Duration>,
    tts_idle_ttl: Option<Duration>,
) -> (bool, bool) {
    let now = Instant::now();
    let reaped_asr = reap_slot_if_idle(&mut lock(asr_server()), now, asr_idle_ttl);
    let reaped_tts = reap_slot_if_idle(&mut lock(tts_server()), now, tts_idle_ttl);
    (reaped_asr, reaped_tts)
}

/// 常驻合成一句到 TTS_WAV。Err = 常驻不可用（调用方落一次性路径）。
fn resident_tts(text: &str) -> Result<(), String> {
    let mut slot = lock(tts_server());
    if slot.is_none() {
        *slot = Some(VoiceServer::spawn(AG_TTS, &["--serve", TTS_WAV])?);
    }
    let srv = slot.as_mut().unwrap();
    match srv.roundtrip(text, Duration::from_secs(120)) {
        Ok(line) if line.starts_with("OK ") => Ok(()),
        Ok(line) => Err(format!("aginx-tts: {line}")), // server 活着，这句真失败
        Err(e) => {
            srv.kill();
            *slot = None; // 死/挂——清掉，下一次调用重 spawn
            Err(e)
        }
    }
}

/// 常驻识别 HEAR_WAV。Err = 常驻不可用（调用方落一次性路径）。
fn resident_asr() -> Result<String, String> {
    let mut slot = lock(asr_server());
    if slot.is_none() {
        *slot = Some(VoiceServer::spawn(AG_ASR, &["--serve"])?);
    }
    let srv = slot.as_mut().unwrap();
    match srv.roundtrip(HEAR_WAV, Duration::from_secs(60)) {
        Ok(line) if line.starts_with("OK ") => Ok(line[3..].trim().to_string()),
        Ok(line) => Err(format!("aginx-asr: {line}")),
        Err(e) => {
            srv.kill();
            *slot = None;
            Err(e)
        }
    }
}

/// WAV 字节 → 文本（sense-voice 子进程；常驻优先，失败落一次性）。
pub fn local_asr(wav: &[u8]) -> Result<String, String> {
    fs::write(HEAR_WAV, wav).map_err(|e| format!("hear tmp: {e}"))?;
    let text = match resident_asr() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("aginx-voice: asr serve {e} — one-shot");
            let mut cmd = Command::new(AG_ASR);
            cmd.arg(HEAR_WAV);
            pin_big_cores(&mut cmd);
            let out = cmd.output().map_err(|e| format!("aginx-asr spawn: {e}"))?;
            if !out.status.success() {
                return Err(format!(
                    "aginx-asr {}: {}",
                    out.status,
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        }
    };
    let text = tidy_asr_text(&text);
    if !asr_text_ok(&text) {
        return Err(format!("aginx-asr unusable {text:?}"));
    }
    Ok(text)
}

/// 文本 → 扬声器：分句流水（M42e 续：整段合成完才放是长句延迟的大头）。
/// 按句读切句，第一句合成完立即起放音，后续句在放音中由常驻 server
/// 并行合成——server 是独立进程，snd-play 放音不占它。TTS wav → FIR 升采
/// 样 48k → 声道复制（quirk）→ snd-play。常驻不可用/中途挂 → 整段一次性兜底。
pub fn local_speak(text: &str) -> Result<(), String> {
    let spoken = expand_digit_chains(text);
    if speak_streamed(&split_clauses(&spoken)).is_ok() {
        return Ok(());
    }
    eprintln!("aginx-voice: tts serve failed — one-shot");
    let mut cmd = Command::new(AG_TTS);
    cmd.args([&spoken, TTS_WAV]);
    pin_big_cores(&mut cmd);
    let out = cmd.output().map_err(|e| format!("aginx-tts spawn: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "aginx-tts {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let wav = fs::read(TTS_WAV).map_err(|e| format!("tts read: {e}"))?;
    let samples = stage_wav(&wav)?;
    play_stereo_blocking(samples)
}

/// 逐句流水：合成一句 → 转 raw 落盘 → 等上一句放完 → 接棒放本句。
/// 播报期间若用户按住屏幕语音条（HOLD_FILE 出现），立即中止剩余播报实现触摸打断。
fn speak_streamed(clauses: &[String]) -> Result<(), String> {
    let mut playing: Option<(Child, u32)> = None;
    for c in clauses {
        if std::path::Path::new(crate::face::HOLD_FILE).exists() {
            if let Some((mut prev, _)) = playing.take() {
                let _ = prev.kill();
                let _ = prev.wait();
            }
            return Ok(());
        }
        resident_tts(c)?;
        let wav = fs::read(TTS_WAV).map_err(|e| format!("tts read: {e}"))?;
        let samples = stage_wav(&wav)?;
        if let Some((mut prev, budget)) = playing.take()
            && wait_play_interruptible(&mut prev, budget)? {
                return Ok(());
            }
        if std::path::Path::new(crate::face::HOLD_FILE).exists() {
            return Ok(());
        }
        if let Some(child) = play_stereo_spawn()? {
            playing = Some((child, (samples / rate() as usize + 5) as u32));
        }
    }
    if let Some((mut last, budget)) = playing.take() {
        let _ = wait_play_interruptible(&mut last, budget)?;
    }
    Ok(())
}

/// 等 snd-play 放完；若中途用户按住语音条（HOLD_FILE），立刻杀掉放音并返回 Ok(true)（打断）。
fn wait_play_interruptible(child: &mut Child, secs: u32) -> Result<bool, String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs as u64);
    loop {
        if std::path::Path::new(crate::face::HOLD_FILE).exists() {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(true);
        }
        match child.try_wait() {
            Ok(Some(st)) => {
                return if st.success() {
                    Ok(false)
                } else {
                    Err(format!("exit {st}"))
                };
            }
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("timeout".into());
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(e) => return Err(format!("wait: {e}")),
        }
    }
}

/// wav（TTS 产物）→ FIR 升采样 48k → 7.5k 低通 → 声道布局展开（quirk）
/// 写 /tmp/aginx-voice-tts.raw，返回样本数（放音等待预算用）。
fn stage_wav(wav: &[u8]) -> Result<usize, String> {
    let (off, len) = wav_data_span(wav)?;
    let src_rate = wav_rate(wav)?;
    let up = if src_rate != rate() {
        resample(&wav[off..off + len], src_rate, rate())?
    } else {
        wav[off..off + len].to_vec()
    };
    let up = lowpass(&up, rate(), 7_500.0);
    let samples = up.len() / 2;
    let out = dup_to_playback(&up);
    fs::write("/tmp/aginx-voice-tts.raw", &out).map_err(|e| format!("tts tmp: {e}"))?;
    Ok(samples)
}

// ---------------- base64（复用 baize_common 单真源） ----------------

pub fn b64_encode(data: &[u8]) -> String {
    baize_common::jianmu::base64_encode(data)
}

// ---------------- 子进程等待 ----------------

/// 轮询等子进程退出，超秒数杀之（返回错误）。wifi-join/snd-play 都可能挂。
pub fn wait_limited(child: &mut Child, secs: u32) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs as u64);
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                return if st.success() {
                    Ok(())
                } else {
                    Err(format!("exit {st}"))
                };
            }
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("timeout".into());
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(e) => return Err(format!("wait: {e}")),
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b64_known_vectors() {
        assert_eq!(b64_encode(b""), "");
        assert_eq!(b64_encode(b"f"), "Zg==");
        assert_eq!(b64_encode(b"fo"), "Zm8=");
        assert_eq!(b64_encode(b"foo"), "Zm9v");
        assert_eq!(b64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn vol_clamped_to_audible_floor() {
        // D14：地板值来自 device.toml——host 读真档案（本 crate 唯一进 hwd
        // 的测试，env 无竞态）。红皮档案 volume_min=20：键调/文件都不能把
        // 纯语音产品调成哑巴（2026-09-03 收据）
        unsafe {
            std::env::set_var(
                "AGINX_DEVICE_TOML",
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../devices/redfin/device.toml" // D14-exempt: reads the real profile
                ),
            );
        }
        assert_eq!(clamp_vol(0), 20);
        assert_eq!(clamp_vol(-30), 20);
        assert_eq!(clamp_vol(19), 20);
        assert_eq!(clamp_vol(20), 20);
        assert_eq!(clamp_vol(60), 60);
        assert_eq!(clamp_vol(100), 100);
        assert_eq!(clamp_vol(150), 100);
    }

    #[test]
    fn lazy_local_voice_warm_policy_and_idle_reap() {
        let mut cfg = crate::wake::VoiceConfig {
            mode: crate::wake::VoiceMode::Ptt,
            auto_speak: false,
            ..Default::default()
        };

        // Negative: PTT + cloud ASR + auto_speak=false must NOT pre-warm 596MB daemons at boot
        assert!(!should_warm_local_asr(&cfg, true, true));
        assert!(!should_warm_local_tts(&cfg, true));

        // Positive: PTT without cloud ASR warms local ASR as primary; Wake mode always warms ASR
        assert!(should_warm_local_asr(&cfg, false, true));
        assert!(!should_warm_local_asr(&cfg, false, false));
        cfg.mode = crate::wake::VoiceMode::Wake;
        assert!(should_warm_local_asr(&cfg, true, true));

        // Positive: auto_speak=true warms TTS only when installed
        cfg.auto_speak = true;
        assert!(should_warm_local_tts(&cfg, true));
        assert!(!should_warm_local_tts(&cfg, false));

        // Positive & Negative: VoiceServer idle reap kills expired server and preserves active one
        let mut slot = Some(VoiceServer::spawn("/bin/cat", &[]).expect("spawn cat"));
        let created = slot.as_ref().unwrap().last_used;
        // Negative: None TTL never reaps; before TTL never reaps
        assert!(!reap_slot_if_idle(&mut slot, created + Duration::from_secs(600), None));
        assert!(slot.is_some());
        assert!(!reap_slot_if_idle(
            &mut slot,
            created + Duration::from_secs(60),
            Some(Duration::from_secs(300)),
        ));
        assert!(slot.is_some());
        // Positive: past TTL reaps child and clears slot
        assert!(reap_slot_if_idle(
            &mut slot,
            created + Duration::from_secs(301),
            Some(Duration::from_secs(300)),
        ));
        assert!(slot.is_none());
    }

    #[test]
    fn vol_step_clamps_bounds_and_persists() {
        let dir = std::env::temp_dir().join(format!("baize-vol-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("vol");

        assert_eq!(vol_step_at(&p, 56, 6, 20, 72), 62);
        assert_eq!(std::fs::read_to_string(&p).unwrap().trim(), "62");
        // Clamp ceiling
        assert_eq!(vol_step_at(&p, 70, 6, 20, 72), 72);
        // Clamp floor
        assert_eq!(vol_step_at(&p, 22, -6, 20, 72), 20);
        assert_eq!(std::fs::read_to_string(&p).unwrap().trim(), "20");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
