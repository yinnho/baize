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
        .unwrap_or(60);
    VOL.store(v, Ordering::Relaxed);
    v
}

/// ±delta 钳 20-100，写 VOL_FILE 持久，返回新值。
#[allow(dead_code)]
pub fn adjust_vol(delta: i32) -> u8 {
    let v = clamp_vol(vol() as i32 + delta);
    VOL.store(v, Ordering::Relaxed);
    let _ = std::fs::create_dir_all("/var/lib/aginx/voice");
    let _ = std::fs::write(VOL_FILE, v.to_string());
    v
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

/// mono S16 → 播放声道布局（D14：行为开关 [quirks] playback_dup_mono，
/// 槽数 = [audio] playback_channels）。true：每样本复制进全部声道槽
/// （L=R 铁律，收据见 speak() 注）；false：单声道后端原样直写。两处
/// TTS 落盘点（brain speak / 本地 stage_wav）共用，行为必须一致。
fn dup_to_playback(mono: &[u8]) -> Vec<u8> {
    let p = hwd::load_or_exit();
    let n = p.audio.playback_channels as usize;
    if !p.quirks.playback_dup_mono || n <= 1 {
        return mono.to_vec();
    }
    let mut out = Vec::with_capacity(mono.len() * n);
    for s in mono.chunks_exact(2) {
        for _ in 0..n {
            out.extend_from_slice(s);
        }
    }
    out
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

fn is_all_zero_pcm(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(|&b| b == 0)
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

/// 面向离线/云端中文 ASR 的语音前端 DSP：
/// 1. 混单声道 + 切首 45ms 触摸按屏瞬态（含 15ms 淡入防爆音）
/// 2. 120 Hz 一阶高通滤波（彻底去直流偏置与手持低频震动）
/// 3. 48 kHz → 16 kHz 5-tap 低通 + 3:1 降采样（直供 sherpa-onnx 原生 16kHz）
/// 4. 50ms 帧能量头尾静音裁剪（保留 150ms 前导 + 200ms 尾音）
/// 5. 噪声门（有效 RMS < 35 判静音拒收）+ 自适应 AGC 归一至 ~15% RMS（上限 16x，峰值 ≤ 85%）
pub fn preprocess_for_asr(raw: &[u8], src_rate: u32, chans: u32) -> Option<(Vec<u8>, u32)> {
    let ch = chans.max(1) as usize;
    let total_frames = raw.len() / (2 * ch);
    if src_rate == 0 || total_frames < (src_rate as usize / 10) {
        return None;
    }

    // 1. 转为 f32 mono；时长 >350ms 时裁掉前 45ms 按屏瞬态
    let skip = if total_frames * 1000 / src_rate as usize > 350 {
        (src_rate as usize * 45 / 1000).min(total_frames / 4)
    } else {
        0
    };
    let mut mono = Vec::with_capacity(total_frames - skip);
    for f in skip..total_frames {
        let mut acc = 0.0f32;
        for c in 0..ch {
            let off = (f * ch + c) * 2;
            acc += i16::from_le_bytes([raw[off], raw[off + 1]]) as f32;
        }
        mono.push(acc / ch as f32);
    }
    if mono.is_empty() {
        return None;
    }

    // 2. 120 Hz 一阶高通（去 DC 与低频手持/风噪）
    let rc = 1.0f32 / (2.0 * std::f32::consts::PI * 120.0);
    let dt = 1.0f32 / src_rate as f32;
    let alpha = rc / (rc + dt);
    let mut hp = vec![0.0f32; mono.len()];
    for i in 1..mono.len() {
        hp[i] = alpha * (hp[i - 1] + mono[i] - mono[i - 1]);
    }
    // 15ms 线性淡入，消掉截断沿
    let fade = (src_rate as usize * 15 / 1000).min(hp.len());
    for (i, sample) in hp.iter_mut().take(fade).enumerate() {
        *sample *= i as f32 / fade.max(1) as f32;
    }

    // 3. 48kHz -> 16kHz 5-tap 低通降采样（直喂 ASR 原生采样率）
    let (mut ds, out_rate) = if src_rate == 48_000 && hp.len() >= 16 {
        let mut out = Vec::with_capacity(hp.len() / 3);
        let mut i = 2usize;
        while i + 2 < hp.len() {
            out.push((hp[i - 2] + 2.0 * hp[i - 1] + 3.0 * hp[i] + 2.0 * hp[i + 1] + hp[i + 2]) / 9.0);
            i += 3;
        }
        (out, 16_000u32)
    } else {
        (hp, src_rate)
    };

    // 4. 50ms 帧能量头尾静音裁剪（留 300ms 前导保住 sh/s/f 轻辅音 + 200ms 尾音，
    // 借鉴 dsh-skydive-win capture() 保护句首轻音的经验）
    let fstep = (out_rate as usize / 20).max(1);
    let mut frms: Vec<f32> = Vec::with_capacity(ds.len().div_ceil(fstep));
    let mut max_f = 0.0f32;
    for chunk in ds.chunks(fstep) {
        let e = (chunk.iter().map(|&x| x * x).sum::<f32>() / chunk.len() as f32).sqrt();
        if e > max_f {
            max_f = e;
        }
        frms.push(e);
    }
    let thr = (max_f * 0.08).max(55.0);
    let first_act = frms.iter().position(|&v| v >= thr);
    let last_act = frms.iter().rposition(|&v| v >= thr);
    if let (Some(a), Some(b)) = (first_act, last_act) {
        let i0 = a.saturating_sub(6) * fstep;
        let i1 = ((b + 5) * fstep).min(ds.len());
        if i1 > i0 {
            ds = ds[i0..i1].to_vec();
        }
    }

    // 5. 噪声门 + 自适应 AGC（目标 RMS=5000 ≈ 15%，增益上限 16x，峰值 ≤ 85%）
    if ds.len() < (out_rate as usize * 12 / 100) {
        return None;
    }
    let cur_rms = (ds.iter().map(|&x| x * x).sum::<f32>() / ds.len() as f32).sqrt();
    if cur_rms < 35.0 {
        return None;
    }
    let cur_peak = ds.iter().fold(1.0f32, |m, &x| m.max(x.abs()));
    let gain = (5000.0 / cur_rms)
        .min(28_000.0 / cur_peak)
        .min(16.0)
        .max(1.0);

    let mut out = Vec::with_capacity(ds.len() * 2);
    for &x in &ds {
        let v = (x * gain).round().clamp(-32767.0, 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    eprintln!(
        "aginx-voice: dsp {}Hz->{}Hz {:.2}s rms={:.0}->{:.0} gain={:.1}x",
        src_rate,
        out_rate,
        ds.len() as f32 / out_rate as f32,
        cur_rms,
        cur_rms * gain,
        gain
    );
    Some((out, out_rate))
}

fn pcm_has_signal(raw: &[u8]) -> bool {
    raw.chunks_exact(2).any(|c| {
        i16::from_le_bytes([c[0], c[1]]).unsigned_abs() > 64
    })
}

// ---------------- wav ----------------

pub fn wav_wrap(raw: &[u8], rate: u32, chans: u32) -> Vec<u8> {
    let mut h = Vec::with_capacity(44 + raw.len());
    let byte_rate = rate * chans * 2;
    let block_align = (chans * 2) as u16;
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&((36 + raw.len()) as u32).to_le_bytes());
    h.extend_from_slice(b"WAVE");
    h.extend_from_slice(b"fmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes()); // PCM
    h.extend_from_slice(&(chans as u16).to_le_bytes());
    h.extend_from_slice(&rate.to_le_bytes());
    h.extend_from_slice(&byte_rate.to_le_bytes());
    h.extend_from_slice(&block_align.to_le_bytes());
    h.extend_from_slice(&16u16.to_le_bytes()); // bits
    h.extend_from_slice(b"data");
    h.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    h.extend_from_slice(raw);
    h
}

/// 遍历 RIFF 块找 data 的 (offset, len)。TTS 产物块序不保证 44 定长。
pub fn wav_data_span(wav: &[u8]) -> Result<(usize, usize), String> {
    if wav.len() < 12 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err("not riff".into());
    }
    let mut off = 12;
    while off + 8 <= wav.len() {
        let id = &wav[off..off + 4];
        let sz =
            u32::from_le_bytes([wav[off + 4], wav[off + 5], wav[off + 6], wav[off + 7]]) as usize;
        let body = off + 8;
        if body + sz > wav.len() {
            // brain 的 TTS 是流式合成：未知长度打成 0x7fffffff 哨兵
            // (2026-09-04 设备收据)。data 块实际跑到文件尾——只有 data
            // 可以这么收敛，fmt 被截是真错误。
            if id == b"data" {
                let len = wav.len() - body - (wav.len() - body) % 2;
                return Ok((body, len));
            }
            return Err("riff chunk overruns".into());
        }
        if id == b"data" {
            return Ok((body, sz));
        }
        off = body + sz + (sz % 2); // 块按 2 对齐
    }
    Err("no data chunk".into())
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

// ---------------- 免费云端 OpenAI 兼容 ASR（方案 A：硅基流动 / Groq / 自定义）----------------

pub const SILICONFLOW_ASR_URL: &str = "https://api.siliconflow.cn/v1/audio/transcriptions";
pub const SILICONFLOW_ASR_MODEL: &str = "FunAudioLLM/SenseVoiceSmall";
pub const GROQ_ASR_URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";
pub const GROQ_ASR_MODEL: &str = "whisper-large-v3-turbo";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudAsrConfig {
    pub provider: String, // "siliconflow" | "groq" | "openai" | "custom"
    pub url: String,
    pub model: String,
    pub api_key: String,
    pub language: String,
}

impl CloudAsrConfig {
    /// Resolve free cloud ASR configuration from `/home/ui/voice.toml` + process env + `/etc/aginx/env`.
    /// Keys live strictly in `/etc/aginx/env` (never in `voice.toml` or logs).
    pub fn resolve(vcfg: &crate::wake::VoiceConfig) -> Option<Self> {
        let env_file_map = read_env_file("/etc/aginx/env");
        Self::resolve_with_env(vcfg, |k| {
            std::env::var(k)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| env_file_map.get(k).cloned())
        })
    }

    pub fn resolve_with_env<F>(vcfg: &crate::wake::VoiceConfig, get_env: F) -> Option<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let clean = |opt: Option<String>| -> Option<String> {
            opt.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        };
        let pick = |toml_v: &str, env_k: &str, default_v: &str| -> String {
            if !toml_v.trim().is_empty() {
                return toml_v.trim().to_string();
            }
            if let Some(ev) = clean(get_env(env_k)) {
                return ev;
            }
            default_v.to_string()
        };

        let prov = vcfg.asr_provider.trim().to_ascii_lowercase();
        if prov == "local" {
            return None;
        }

        let sf_key = clean(get_env("SILICONFLOW_API_KEY"));
        let groq_key = clean(get_env("GROQ_API_KEY"));
        let generic_key = clean(get_env("BAIZE_ASR_API_KEY")).or_else(|| clean(get_env("OPENAI_API_KEY")));
        let generic_url = clean(get_env("BAIZE_ASR_URL"));

        let (resolved_prov, url, model, api_key) = match prov.as_str() {
            "siliconflow" => {
                let key = sf_key.or(generic_key)?;
                (
                    "siliconflow".to_string(),
                    pick(&vcfg.asr_url, "BAIZE_ASR_URL", SILICONFLOW_ASR_URL),
                    pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", SILICONFLOW_ASR_MODEL),
                    key,
                )
            }
            "groq" => {
                let key = groq_key.or(generic_key)?;
                (
                    "groq".to_string(),
                    pick(&vcfg.asr_url, "BAIZE_ASR_URL", GROQ_ASR_URL),
                    pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", GROQ_ASR_MODEL),
                    key,
                )
            }
            "openai" | "custom" => {
                let url = pick(&vcfg.asr_url, "BAIZE_ASR_URL", "");
                if url.is_empty() {
                    return None;
                }
                let key = generic_key.or(sf_key).or(groq_key)?;
                (
                    prov,
                    url,
                    pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", "whisper-1"),
                    key,
                )
            }
            _ => {
                // "auto": explicit BAIZE_ASR_URL > SiliconFlow (domestic free) > Groq (free Whisper)
                if let (Some(u), Some(k)) = (generic_url, generic_key.clone()) {
                    (
                        "custom".to_string(),
                        if !vcfg.asr_url.trim().is_empty() {
                            vcfg.asr_url.trim().to_string()
                        } else {
                            u
                        },
                        pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", "whisper-1"),
                        k,
                    )
                } else if let Some(k) = sf_key {
                    (
                        "siliconflow".to_string(),
                        pick(&vcfg.asr_url, "BAIZE_ASR_URL", SILICONFLOW_ASR_URL),
                        pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", SILICONFLOW_ASR_MODEL),
                        k,
                    )
                } else if let Some(k) = groq_key {
                    (
                        "groq".to_string(),
                        pick(&vcfg.asr_url, "BAIZE_ASR_URL", GROQ_ASR_URL),
                        pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", GROQ_ASR_MODEL),
                        k,
                    )
                } else {
                    return None;
                }
            }
        };

        Some(CloudAsrConfig {
            provider: resolved_prov,
            url,
            model,
            api_key,
            language: vcfg.asr_language.trim().to_string(),
        })
    }

    /// Resolve ordered fallback chain of configured free cloud ASR providers (primary -> secondary).
    /// When `asr_provider = "auto"` and BOTH SiliconFlow & Groq keys are configured, returns both so
    /// a transient 429 / geo-block / outage on one seamlessly fails over to the other!
    pub fn resolve_chain(vcfg: &crate::wake::VoiceConfig) -> Vec<Self> {
        let env_file_map = read_env_file("/etc/aginx/env");
        Self::resolve_chain_with_env(vcfg, |k| {
            std::env::var(k)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| env_file_map.get(k).cloned())
        })
    }

    pub fn resolve_chain_with_env<F>(vcfg: &crate::wake::VoiceConfig, get_env: F) -> Vec<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut chain = Vec::new();
        let Some(primary) = Self::resolve_with_env(vcfg, &get_env) else {
            return chain;
        };
        let prov = vcfg.asr_provider.trim().to_ascii_lowercase();
        let primary_prov = primary.provider.clone();
        chain.push(primary);

        // Only attach secondary cloud failover in "auto" mode (explicit provider honors user choice)
        if prov == "auto" || prov.is_empty() {
            let clean = |k: &str| {
                get_env(k)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            };
            if primary_prov != "groq" {
                if let Some(k) = clean("GROQ_API_KEY") {
                    chain.push(CloudAsrConfig {
                        provider: "groq".into(),
                        url: GROQ_ASR_URL.into(),
                        model: GROQ_ASR_MODEL.into(),
                        api_key: k,
                        language: vcfg.asr_language.trim().to_string(),
                    });
                }
            }
            if primary_prov != "siliconflow" {
                if let Some(k) = clean("SILICONFLOW_API_KEY") {
                    chain.push(CloudAsrConfig {
                        provider: "siliconflow".into(),
                        url: SILICONFLOW_ASR_URL.into(),
                        model: SILICONFLOW_ASR_MODEL.into(),
                        api_key: k,
                        language: vcfg.asr_language.trim().to_string(),
                    });
                }
            }
        }
        chain
    }

    pub fn describe(&self) -> String {
        format!("{}:{}", self.provider, self.model)
    }
}

/// True when EITHER a free cloud ASR backend is configured OR local `aginx-asr` is installed.
/// Allows devices with ZERO local ASR binary/model to run full wake + PTT + voice input!
pub fn asr_backend_ready(vcfg: &crate::wake::VoiceConfig) -> bool {
    CloudAsrConfig::resolve(vcfg).is_some() || local_asr_ready()
}

fn read_env_file(path: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return map;
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let body = trimmed.strip_prefix("export ").unwrap_or(trimmed).trim();
        if let Some((k, v)) = body.split_once('=') {
            let key = k.trim();
            let val = v
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .trim()
                .to_string();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key.to_string(), val);
            }
        }
    }
    map
}

/// Choose proxy URI for a Cloud ASR target:
/// - Explicit `BAIZE_ASR_PROXY` / `ALL_PROXY` / `HTTPS_PROXY` wins (set `"none"` to force direct);
/// - Domestic `.cn` endpoints (e.g. SiliconFlow) stay direct IPv4 for lowest latency;
/// - Overseas endpoints (e.g. Groq / OpenAI) auto-detect local `socks5h://127.0.0.1:8800`
///   (same convention as `diting` on Pixel 5) so geo-blocked APIs work out of the box!
fn resolve_asr_proxy_uri(cfg: &CloudAsrConfig) -> Option<String> {
    let env_map = read_env_file("/etc/aginx/env");
    let get = |k: &str| {
        std::env::var(k)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| env_map.get(k).cloned())
    };
    if let Some(explicit) = get("BAIZE_ASR_PROXY") {
        let t = explicit.trim();
        if t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("direct") {
            return None;
        }
        return Some(t.to_string());
    }
    let is_local_or_cn = cfg.url.contains("127.0.0.1")
        || cfg.url.contains("localhost")
        || cfg.url.contains(".cn/")
        || cfg.provider == "siliconflow";
    if is_local_or_cn {
        return None;
    }
    if let Some(p) = get("ALL_PROXY").or_else(|| get("HTTPS_PROXY")) {
        let t = p.trim();
        if !t.is_empty() && !t.eq_ignore_ascii_case("none") {
            return Some(t.to_string());
        }
    }
    if baize_common::local_socks_proxy_open(baize_common::DEFAULT_SOCKS_PROXY_ADDR) {
        return Some(baize_common::DEFAULT_SOCKS_PROXY_URL.to_string());
    }
    None
}

fn asr_http_agent_direct() -> &'static ureq::Agent {
    static DIRECT: OnceLock<ureq::Agent> = OnceLock::new();
    DIRECT.get_or_init(|| {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .ip_family(ureq::config::IpFamily::Ipv4Only)
            .timeout_connect(Some(Duration::from_secs(8)))
            .timeout_recv_body(Some(Duration::from_secs(20)))
            .build();
        ureq::Agent::new_with_config(config)
    })
}

fn asr_http_agent_for(cfg: &CloudAsrConfig) -> ureq::Agent {
    if let Some(proxy_uri) = resolve_asr_proxy_uri(cfg) {
        if let Ok(proxy) = ureq::Proxy::new(&proxy_uri) {
            let config = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .proxy(Some(proxy))
                .timeout_connect(Some(Duration::from_secs(10)))
                .timeout_recv_body(Some(Duration::from_secs(20)))
                .build();
            return ureq::Agent::new_with_config(config);
        }
    }
    asr_http_agent_direct().clone()
}

/// Build an RFC 7578 `multipart/form-data` payload for OpenAI-compatible `/v1/audio/transcriptions`.
pub fn build_asr_multipart(
    boundary: &str,
    wav: &[u8],
    cfg: &CloudAsrConfig,
    wake_word: &str,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(wav.len() + 512);

    // File part
    out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    out.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\n\
          Content-Type: audio/wav\r\n\r\n",
    );
    out.extend_from_slice(wav);
    out.extend_from_slice(b"\r\n");

    let mut push_field = |name: &str, value: &str| {
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                .as_bytes(),
        );
    };

    push_field("model", &cfg.model);

    // SiliconFlow SenseVoiceSmall strictly wants only `file` + `model`;
    // Groq / OpenAI Whisper benefit from `response_format`, `language`, and a short vocabulary `prompt`.
    if cfg.provider != "siliconflow" {
        push_field("response_format", "json");
        if !cfg.language.is_empty() {
            push_field("language", &cfg.language);
        }
        let ww = if wake_word.trim().is_empty() {
            "小白泽"
        } else {
            wake_word.trim()
        };
        let prompt = format!("{ww}、白泽、数独、极速飞车、Claude Code、Grok、恢复主屏、应用桌面");
        push_field("prompt", &prompt);
    }

    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    out
}

/// Transcribe 16kHz mono WAV via free OpenAI-compatible Cloud ASR (SiliconFlow / Groq / Custom).
/// Never leaks `cfg.api_key` into returned error strings.
pub fn cloud_asr(wav: &[u8], cfg: &CloudAsrConfig, wake_word: &str) -> Result<String, String> {
    if wav.len() < 44 {
        return Err("cloud asr: wav too short".into());
    }
    let boundary = "----BaizeAsrBoundary9f3a2c71";
    let body = build_asr_multipart(boundary, wav, cfg, wake_word);
    let content_type = format!("multipart/form-data; boundary={boundary}");

    let resp = asr_http_agent_for(cfg)
        .post(&cfg.url)
        .header("Authorization", &format!("Bearer {}", cfg.api_key))
        .header("User-Agent", "baize-voice/0.2")
        .header("Content-Type", &content_type)
        .send(&body[..])
        .map_err(|e| format!("cloud asr ({}) request failed: {e}", cfg.provider))?;

    let status = resp.status().as_u16();
    let txt = resp
        .into_body()
        .read_to_string()
        .map_err(|e| format!("cloud asr ({}) read body failed: {e}", cfg.provider))?;

    if status != 200 {
        let preview = txt.chars().take(180).collect::<String>().replace(&cfg.api_key, "***");
        return Err(format!("cloud asr ({}) http {status}: {preview}", cfg.provider));
    }

    let v: serde_json::Value = serde_json::from_str(&txt)
        .map_err(|e| format!("cloud asr ({}) invalid json: {e}", cfg.provider))?;
    let raw_text = v
        .get("text")
        .and_then(|t| t.as_str())
        .ok_or_else(|| format!("cloud asr ({}) missing text field", cfg.provider))?;

    let clean = tidy_asr_text(raw_text);
    if !asr_text_ok(&clean) {
        return Err(format!("cloud asr ({}) unusable {clean:?}", cfg.provider));
    }
    Ok(clean)
}

/// 钉推理子进程到大核（拓扑来自 device.toml [affinity] big_cores——A76 大
/// 核档；不钉则调度器会把两个推理线程摊上小核——实测同一句 11.5s vs
/// 8.7s，M42e）。pre_exec 里只能做 async-signal-safe 的调用；
/// sched_setaffinity 是裸系统调用零 malloc，安全（cores Vec 在闭包外构建，
/// 闭包内只读遍历）。钉不上（拓扑不符/host 测试）就随它跑，不算错。
#[cfg(target_os = "linux")]
fn pin_big_cores(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    let cores = hwd::load_or_exit().affinity.big_cores.clone();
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
#[cfg(not(target_os = "linux"))]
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

/// 借鉴 dsh-skydive-win/asr.py 的 SenseVoice 后处理流水线（纯 Rust 零开销）：
/// 1. 剥离 SenseVoice `<|...|>` 标签、句首语气口头禅（嗯/呃/啊/哦/那个/就是）与汉字间误插空格
/// 2. 应用内置高频同音纠偏表 + `/home/ui/voice-hotwords.txt`（支持每行 `错词=正词` 或热词模糊吸附）
pub fn tidy_asr_text(raw: &str) -> String {
    let home = std::env::var("AGINX_HOME")
        .or_else(|_| std::env::var("BAIZE_HOME"))
        .unwrap_or_else(|_| "/home".to_string());
    let custom = std::path::PathBuf::from(home).join("ui/voice-hotwords.txt");
    tidy_asr_text_with_file(raw, Some(&custom))
}

fn tidy_asr_text_with_file(raw: &str, hotwords_path: Option<&std::path::Path>) -> String {
    // 1. 去掉 `<|zh|><|NEUTRAL|><|Speech|>` 等 SenseVoice 内部标签
    let mut s = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(a) = rest.find("<|") {
        s.push_str(&rest[..a]);
        if let Some(b) = rest[a + 2..].find("|>") {
            rest = &rest[a + 2 + b + 2..];
        } else {
            rest = "";
            break;
        }
    }
    s.push_str(rest);

    // 2. 去掉两个汉字之间的多余空格
    let chars: Vec<char> = s.trim().chars().collect();
    let mut compact = String::with_capacity(s.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == ' '
            && i > 0
            && i + 1 < chars.len()
            && is_cjk(chars[i - 1])
            && is_cjk(chars[i + 1])
        {
            continue;
        }
        compact.push(c);
    }

    // 3. 剥离句首口头禅填充词（如「嗯，」「那个，」「呃」）
    let mut text = compact.trim().to_string();
    loop {
        let before = text.clone();
        let trimmed = text.trim_start_matches(['，', ',', '。', '！', '？', '、', '：', ':', ' ']);
        text = trimmed.to_string();
        for head in ["那个", "然后", "就是", "这个", "嗯", "呃", "啊", "哦", "唉", "哎"] {
            if let Some(after) = text.strip_prefix(head) {
                let after_clean = after.trim_start_matches(['，', ',', '。', '！', '？', '、', '：', ':', ' ']);
                // 仅当后面还有实质内容时才剥离句首口头禅，避免把纯单字误删成空串
                if !after_clean.is_empty() {
                    text = after_clean.to_string();
                    break;
                }
            }
        }
        if text == before {
            break;
        }
    }

    // 4. 内置白泽高频同音纠偏（SenseVoice int8 真机实测高频错词）
    const BUILTIN_FIXES: &[(&str, &str)] = &[
        ("百择", "白泽"),
        ("白则", "白泽"),
        ("百泽", "白泽"),
        ("拜泽", "白泽"),
        ("基面", "界面"),
        ("镜面", "界面"),
        ("把姿势放大", "把字号放大"),
        ("把姿势调大", "把字号调大"),
        ("字耗", "字号"),
        ("禅艺大师中", "禅意大时钟"),
        ("禅一档时钟", "禅意大时钟"),
        ("禅意大师中", "禅意大时钟"),
        ("禅意大师钟", "禅意大时钟"),
        ("禅艺大时钟", "禅意大时钟"),
        ("速读游戏", "数独游戏"),
        ("速读小游戏", "数独小游戏"),
        ("速度游戏", "数独游戏"),
        ("速度小游戏", "数独小游戏"),
        ("数读游戏", "数独游戏"),
        ("数读小游戏", "数独小游戏"),
        ("数读有戏", "数独游戏"),
        ("数独有戏", "数独游戏"),
        ("数读", "数独"),
        ("玩速读", "玩数独"),
        ("打开速读", "打开数独"),
        ("开速读", "开数独"),
        ("做速读", "做数独"),
        ("做个速读", "做个数独"),
        ("做一个速读", "做一个数独"),
        ("来局速读", "来局数独"),
        ("那个速读", "那个数独"),
        ("玩速度", "玩数独"),
        ("打开速度", "打开数独"),
        ("开速度", "开数独"),
        ("做个速度", "做个数独"),
        ("做一个速度", "做一个数独"),
        ("已军训", "已就绪"),
        ("赛博监控仓", "赛博监控舱"),
        ("极光生命和", "极光生命核"),
    ];
    for &(wrong, right) in BUILTIN_FIXES {
        if text.contains(wrong) {
            text = text.replace(wrong, right);
        }
    }
    // 4b. 句内含「九宫格」且误识为「速读」/「速度」，或整句仅喊「速读」→「数独」
    if text.contains("九宫格") && (text.contains("速读") || text.contains("速度")) {
        text = text.replace("速读", "数独").replace("速度", "数独");
    }
    let bare = text.trim_end_matches(['。', '？', '！', '，', ',', '.', '!', '?', ' ']);
    if matches!(bare, "速读" | "数读" | "素读") {
        let suffix = &text[bare.len()..];
        text = format!("数独{suffix}");
    }

    // 5. 热词与用户自定义映射（/home/ui/voice-hotwords.txt：每行 `错词=正词` 或单个热词）
    let mut hotwords: Vec<String> = vec![
        "白泽".into(),
        "禅意大时钟".into(),
        "赛博监控舱".into(),
        "极光生命核".into(),
        "常驻对话流".into(),
        "数独游戏".into(),
        "极简晨报".into(),
        "变形换脸".into(),
    ];
    // 同步吸纳用户自定义唤醒词（/home/ui/voice.toml 的 wake_words），确保 3~6 字自定义唤醒词也享受模糊吸附
    if let Some(hw_path) = hotwords_path {
        if let Some(ui_dir) = hw_path.parent() {
            if let Some(home_dir) = ui_dir.parent() {
                let vcfg = crate::wake::VoiceConfig::load(home_dir);
                for w in vcfg.wake_words {
                    if !hotwords.iter().any(|h| h == &w) {
                        hotwords.push(w);
                    }
                }
            }
        }
    }
    if let Some(p) = hotwords_path {
        if let Ok(content) = fs::read_to_string(p) {
            for line in content.lines() {
                let l = line.trim();
                if l.is_empty() || l.starts_with('#') {
                    continue;
                }
                if let Some((w, r)) = l.split_once('=') {
                    let (w, r) = (w.trim(), r.trim());
                    if !w.is_empty() && !r.is_empty() && text.contains(w) {
                        text = text.replace(w, r);
                    }
                } else if !hotwords.iter().any(|h| h == l) {
                    hotwords.push(l.to_string());
                }
            }
        }
    }

    // 3..=6 字中文热词高相似度窗口吸附（≥75% 字一致且非完全相同，同 dsh-skydive-win nearby）
    for term in hotwords.iter().filter(|t| !t.is_ascii()) {
        let tchars: Vec<char> = term.chars().collect();
        let n = tchars.len();
        if !(3..=6).contains(&n) {
            continue;
        }
        let mut tvec: Vec<char> = text.chars().collect();
        if tvec.len() < n {
            continue;
        }
        for i in 0..=(tvec.len() - n) {
            let win = &tvec[i..i + n];
            if win == tchars.as_slice() || win.iter().any(|c| !is_cjk(*c)) {
                continue;
            }
            let same = win.iter().zip(tchars.iter()).filter(|(a, b)| a == b).count();
            if same * 4 >= n * 3 {
                tvec.splice(i..i + n, tchars.iter().copied());
                text = tvec.into_iter().collect();
                break;
            }
        }
    }

    text
}

fn is_cjk(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

/// sense-voice 在静音/低电平按屏杂音上会幻听出 Oh/The/I/"。"/"嗯。"。
/// 中文机只收下有效汉字或较长文本，并拒收单字语气词杂音幻听。
fn asr_text_ok(text: &str) -> bool {
    let kept: String = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(c))
        .collect();
    if kept.is_empty() {
        return false;
    }
    let n = kept.chars().count();
    if n <= 3 && kept.is_ascii() {
        return false;
    }
    if n == 1 && matches!(kept.as_str(), "嗯" | "啊" | "哦" | "呃" | "唉" | "唔" | "哼" | "呀" | "嘛") {
        return false;
    }
    true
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

/// TTS 前文本整形：长数字链（电话/IP/日期等，链内总位数 ≥5）展开成空格
/// 分隔的逐位数字。melo 的 number.fst 把 11 位连写当整数读——ASR 回环收据
/// 「13800138000」→「138亿0138000」，连字符/空格分段同病（8000→「八千」）；
/// 空格分隔的 ASCII 数字实测逐位念（回环纯数位、无亿万，2026-09-04）。
/// 短链（≤4 位：数量/年份/小数）保持原样交给前端按数读。
fn expand_digit_chains(text: &str) -> String {
    const SEP: &str = "-. "; // 链内组间分隔：连字符/点/空格
    const MIN_DIGITS: usize = 5;
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        // 吞整条链：数字组 (分隔 run + 数字组)*。分隔 run 只有后随数字才算
        // 链内（「第 3 章」的空格不会把 3 和别的数粘起来）。
        let mut j = i;
        let mut groups: Vec<(usize, usize)> = Vec::new();
        loop {
            let gs = j;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            groups.push((gs, j));
            let ss = j;
            while j < chars.len() && SEP.contains(chars[j]) {
                j += 1;
            }
            if !(j < chars.len() && chars[j].is_ascii_digit()) {
                j = ss; // 分隔不属于链，吐回去
                break;
            }
        }
        let total: usize = groups.iter().map(|(a, b)| b - a).sum();
        if total >= MIN_DIGITS {
            // 整链逐位单空格分隔（组界不再多补）
            for &(a, b) in &groups {
                for &c in &chars[a..b] {
                    out.push(c);
                    out.push(' ');
                }
            }
            out.pop(); // 尾随空格
        } else {
            // 短链原样（含组间分隔）—— chars[i..j] 正是整条链的原文跨度
            out.extend(chars[i..j].iter());
        }
        i = j;
    }
    out
}

/// 分句：只在句读（。！？；及 ASCII 对应）切，句 ≥4 字（太短并前句——
/// 放音 <0.5s 会踩接棒宽限期），无标点长段每 60 字硬切，且永不落在数字
/// 链中间（切断 = 两段各自又被前端按整数读）。逗号不是切点——M42e 时为
/// kokoro 慢合成压首响拆得细，melo 常驻后拆太散断语气（用户收据
/// 2026-09-04「不用拆句拆的太散」）。
fn split_clauses(text: &str) -> Vec<String> {
    const MIN: usize = 4;
    const MAX: usize = 60;
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut n = 0;
    for (idx, &ch) in chars.iter().enumerate() {
        cur.push(ch);
        n += 1;
        let stop = matches!(ch, '。' | '！' | '？' | '；' | '.' | '!' | '?' | ';');
        let next_digit = chars.get(idx + 1).is_some_and(|c| c.is_ascii_digit());
        if (stop && n >= MIN || n >= MAX) && !next_digit {
            out.push(std::mem::take(&mut cur));
            n = 0;
        }
    }
    if !cur.is_empty() {
        if cur.chars().count() < MIN {
            match out.last_mut() {
                Some(l) => l.push_str(&cur),
                None => out.push(cur),
            }
        } else {
            out.push(cur);
        }
    }
    if out.is_empty() {
        out.push(text.to_string());
    }
    out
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
        if let Some((mut prev, budget)) = playing.take() {
            if wait_play_interruptible(&mut prev, budget)? {
                return Ok(());
            }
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

/// 从 RIFF 头取采样率（fmt 块 body+4）。
pub fn wav_rate(wav: &[u8]) -> Result<u32, String> {
    if wav.len() < 12 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err("not riff".into());
    }
    let mut off = 12;
    while off + 8 <= wav.len() {
        let id = &wav[off..off + 4];
        let sz =
            u32::from_le_bytes([wav[off + 4], wav[off + 5], wav[off + 6], wav[off + 7]]) as usize;
        let body = off + 8;
        if id == b"fmt " {
            if body + 8 > wav.len() {
                return Err("fmt truncated".into());
            }
            return Ok(u32::from_le_bytes([
                wav[body + 4],
                wav[body + 5],
                wav[body + 6],
                wav[body + 7],
            ]));
        }
        if body + sz > wav.len() {
            return Err("riff chunk overruns".into());
        }
        off = body + sz + (sz % 2);
    }
    Err("no fmt chunk".into())
}

/// S16 mono 线性插值重采样。
/// 窗 sinc 多相 FIR 重采样。M42e 设备收据：线性插值在 44.1k→48k 把
/// 8-11k 齿音镜像折回 12-15k，用户耳朵听出破音；FIR 版同句 A/B 干净
/// （kokoro 24k 时镜像落点不同没暴露）。相数 p=升采样因子、每相 L 抽头、
/// blackman 窗、截止=低侧奈奎斯特——语音带 ≤11.5k，镜像全落阻带。
pub fn resample(raw: &[u8], from: u32, to: u32) -> Result<Vec<u8>, String> {
    if from == to {
        return Ok(raw.to_vec());
    }
    if from == 0 {
        return Err("rate 0".into());
    }
    let s16 = |i: usize| i16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]]) as f32;
    let n = raw.len() / 2;
    if n == 0 {
        return Err("empty pcm".into());
    }
    let g = gcd(from, to);
    let p = (to / g) as usize; // 升采样因子 = 相数
    let q = (from / g) as usize; // 降采样步长（升采样域）
    const L: usize = 16; // 每相抽头
                         // 原型低通 h[j], j<p*L：第一零点在 ±D（D=max(p,q)）的 sinc——通带边
                         // 恰在低侧奈奎斯特；blackman 窗压旁瓣。x∈[-N/2,N/2] 中心对称。
    let n_taps = p * L;
    // 整样本中心（N 偶数 → N/2）：窗对称使各相 DC 和≈1（半样本中心实测
    // 逐相纹波 ±10%，DC 都会泄漏）。
    let center = (n_taps / 2) as f64;
    let d = p.max(q) as f64;
    let mut proto = vec![0f32; n_taps];
    for (j, h) in proto.iter_mut().enumerate() {
        let x = j as f64 - center;
        let s = if x == 0.0 {
            1.0 / d
        } else {
            (std::f64::consts::PI * x / d).sin() / (std::f64::consts::PI * x)
        };
        // blackman：w[0]=w[N-1]=0、中心=1（首版符号写反成倒窗，逐相 DC
        // 纹波 ±10% 的真凶，python 逐行对拍收据）
        let w = blackman(j, n_taps);
        *h = (s * w) as f32;
    }
    // 全局增益补偿：零填塞占空 1/p → 通带增益要 ×p。注意不能逐相归一——
    // 各相和≈1 但带窗纹波，强行拉平会把远心相放大成强杂散（数值对拍收据）。
    let sum: f32 = proto.iter().sum();
    let scale = if sum != 0.0 { p as f32 / sum } else { 1.0 };
    let mut phases = vec![vec![0f32; L]; p];
    for ph in 0..p {
        for k in 0..L {
            phases[ph][k] = proto[ph + k * p] * scale;
        }
    }
    let out_n = n * to as usize / from as usize;
    let mut out = Vec::with_capacity(out_n * 2);
    for i_out in 0..out_n {
        // 升采样域位置 m = i_out*q + center（补偿群延迟）→ 相 ph、输入锚 i
        let m = i_out * q + center as usize;
        let ph = m % p;
        let i = m / p;
        let taps = &phases[ph];
        let mut acc = 0f32;
        for (k, t) in taps.iter().enumerate() {
            let idx = i as isize - k as isize;
            let idx = if idx < 0 {
                0
            } else if idx as usize >= n {
                n - 1
            } else {
                idx as usize
            };
            acc += t * s16(idx);
        }
        let v = acc.clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    Ok(out)
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// blackman：w[0]=w[N-1]=0、中心=1。首版 resample 符号写反成倒窗（逐相 DC
/// 纹波 ±10% 的真凶，python 逐行对拍收据），抽出来两处共用别再写错。
fn blackman(j: usize, n_taps: usize) -> f64 {
    let p = std::f64::consts::PI;
    0.42 - 0.5 * (2.0 * p * j as f64 / (n_taps - 1) as f64).cos()
        + 0.08 * (4.0 * p * j as f64 / (n_taps - 1) as f64).cos()
}

/// 48k 域窗 sinc 低通。M42e 设备收据：melo（44.1k 全带宽）经功放破音，
/// 7.5k 低通版用户判干净——VITS 高频毛刺是真凶；重采样（线性/FIR 同破）、
/// 播放器（tinyalsa tinyplay 对照同破）、麦克风链（Mac 上干净）全排除。
/// 行业同构：WebRTC/LiveKit 语音走 OPUS 语音模式本就 8-12k 带宽，没人
/// 裸放全带宽 VITS。193 抽头（过渡带 ~1k）、DC 全局归一（resample 同理，
/// 不逐窗归一）、边缘钳位。
fn lowpass(raw: &[u8], rate: u32, cutoff: f64) -> Vec<u8> {
    let n = raw.len() / 2;
    if n == 0 || cutoff >= rate as f64 / 2.0 {
        return raw.to_vec();
    }
    const N_TAPS: usize = 193;
    let center = (N_TAPS / 2) as f64;
    let fc = cutoff / rate as f64; // 周期/样本
    let mut h = vec![0f32; N_TAPS];
    for (j, t) in h.iter_mut().enumerate() {
        let x = j as f64 - center;
        let s = if x == 0.0 {
            2.0 * fc
        } else {
            (2.0 * std::f64::consts::PI * fc * x).sin() / (std::f64::consts::PI * x)
        };
        *t = (s * blackman(j, N_TAPS)) as f32;
    }
    let sum: f32 = h.iter().sum();
    let h: Vec<f32> = h.iter().map(|t| t / sum).collect();
    let s16 = |i: usize| i16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]]) as f32;
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let mut acc = 0f32;
        for (k, t) in h.iter().enumerate() {
            let idx = i as isize - center as isize + k as isize;
            let idx = if idx < 0 {
                0
            } else if idx as usize >= n {
                n - 1
            } else {
                idx as usize
            };
            acc += t * s16(idx);
        }
        let v = acc.clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

// ---------------- base64（标准字母表，含 padding；手写避免加依赖） ----------------

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            B64[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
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
    fn wav_wrap_and_span_roundtrip() {
        let raw = vec![0u8; 1000];
        let wav = wav_wrap(&raw, 48_000, 1); // D14-exempt: fixture 速率
        let (off, len) = wav_data_span(&wav).unwrap();
        assert_eq!(&wav[off..off + len], &raw[..]);
        // fmt 块非 data，跳过后命中 data
        assert_eq!(off, 44);
    }

    #[test]
    fn wav_span_handles_extra_chunks() {
        // RIFF + 一个 junk 块（奇数长度，吃 padding）+ data
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&0u32.to_le_bytes());
        w.extend_from_slice(b"WAVE");
        w.extend_from_slice(b"junk");
        w.extend_from_slice(&3u32.to_le_bytes());
        w.extend_from_slice(b"abc");
        w.extend_from_slice(&[0]); // padding
        w.extend_from_slice(b"data");
        w.extend_from_slice(&2u32.to_le_bytes());
        w.extend_from_slice(b"xy");
        let (off, len) = wav_data_span(&w).unwrap();
        assert_eq!(&w[off..off + len], b"xy");
    }

    #[test]
    fn wav_rate_reads_fmt() {
        let raw = vec![0u8; 100];
        assert_eq!(wav_rate(&wav_wrap(&raw, 24_000, 1)).unwrap(), 24_000);
        assert_eq!(wav_rate(&wav_wrap(&raw, 48_000, 1)).unwrap(), 48_000); // D14-exempt: fixture
        assert!(wav_rate(b"not a wav").is_err());
    }

    #[test]
    fn resample_identity_and_upsample() {
        let raw = vec![1u8, 2, 3, 4, 5, 6, 7, 8]; // 4 样本
        assert_eq!(resample(&raw, 48_000, 48_000).unwrap(), raw);
        // 24k→48k：时长不变 → 样本数翻倍
        let up = resample(&raw, 24_000, 48_000).unwrap();
        assert_eq!(up.len(), raw.len() * 2);
        // 单样本输入不越界
        assert_eq!(resample(&[9, 9], 24_000, 48_000).unwrap().len(), 4);
        assert!(resample(&raw, 0, 48_000).is_err());
    }

    #[test]
    fn resample_fir_dc_invariant() {
        // DC 过任意比率仍是同值 DC（每相归一到单位增益）——线性插值时代
        // 的首样本断言不适用于 FIR，DC 不变性是重采样器的底线性质。
        let n = 400;
        let raw: Vec<u8> = (0..n).flat_map(|_| 1000i16.to_le_bytes()).collect();
        for (from, to) in [(44_100u32, 48_000u32), (24_000, 48_000), (48_000, 16_000)] {
            let out = resample(&raw, from, to).unwrap();
            let s: Vec<i16> = out
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]))
                .collect();
            assert_eq!(s.len(), n * to as usize / from as usize);
            // 端部是滤波器暂态（历史钳位），只断言稳态段
            let edge = 64;
            let mid = &s[edge..s.len() - edge];
            assert!(
                mid.iter().all(|&v| (v - 1000).abs() <= 2),
                "{from}->{to} dc leaked: {:?}…{:?}",
                &s[..8.min(s.len())],
                &s[s.len() - 8.min(s.len())..]
            );
        }
    }

    #[test]
    fn lowpass_kills_hf_passes_speech_band() {
        // 12k 正弦（M42e 破音判别：melo 高频毛刺 >7.5k）应被压到噪声级；
        // 440Hz 语音带原样通过。稳态段断言，端部 96 样本是滤波暂态。
        let rate = 48_000u32;
        let sine = |f: f64, n: usize| -> Vec<u8> {
            (0..n)
                .map(|i| {
                    let v = (8000.0
                        * (2.0 * std::f64::consts::PI * f * i as f64 / rate as f64).sin())
                        as i16;
                    v.to_le_bytes().to_vec()
                })
                .flatten()
                .collect::<Vec<u8>>()
        };
        let out = lowpass(&sine(12_000.0, 1000), rate, 7_500.0);
        let s: Vec<i16> = out
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        let hf_peak = s[200..800].iter().map(|v| v.abs()).max().unwrap();
        assert!(hf_peak < 80, "12k leaked through: {hf_peak}");
        let out = lowpass(&sine(440.0, 1000), rate, 7_500.0);
        let s: Vec<i16> = out
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        let sp_peak = s[200..800].iter().map(|v| v.abs()).max().unwrap();
        assert!((sp_peak - 8000).abs() < 200, "440 attenuated: {sp_peak}");
        // 长度不变（原地替换滤波，不动帧结构）
        assert_eq!(out.len(), 2000);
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
    fn split_clauses_punctuation_and_limits() {
        // 句读切句；尾句 3 字 <4 并前句
        assert_eq!(
            split_clauses("已连接无线网络。现在可以开始，对话。"),
            vec!["已连接无线网络。", "现在可以开始，对话。"]
        );
        // 逗号不是切点（melo 常驻后拆散断语气，2026-09-04）——整句一口气
        let cs = split_clauses("无线网络已经连接成功，现在可以。");
        assert_eq!(cs, vec!["无线网络已经连接成功，现在可以。"]);
        // 无标点长段 60 字硬切，内容不丢
        let long = "字".repeat(130);
        let cs = split_clauses(&long);
        assert!(cs.iter().all(|c| c.chars().count() <= 60));
        assert_eq!(cs.concat(), long);
        // 硬切不落数字链中间：链后补刀，链完整进前句或后句
        let t = format!("{}电话{}", "字".repeat(58), "13800138000");
        let cs = split_clauses(&t);
        assert!(cs.iter().all(|c| !c.ends_with(|c: char| c.is_ascii_digit())
            || c.ends_with("13800138000")));
        assert_eq!(cs.concat(), t);
        // 小数点后跟数字不是切点（「3.14」不拦腰断）
        assert_eq!(split_clauses("圆周率是3.14约等于。"), vec!["圆周率是3.14约等于。"]);
        // 空文本给单句（调用方兜底）
        assert_eq!(split_clauses(""), vec![""]);
    }

    #[test]
    fn expand_digit_chains_phone_ip_and_short() {
        // 电话（连字符分段）：总 11 位 ≥5 → 逐位
        assert_eq!(
            expand_digit_chains("TEL 138-0013-8000"),
            "TEL 1 3 8 0 0 1 3 8 0 0 0"
        );
        // 连写
        assert_eq!(
            expand_digit_chains("电话13800138000。"),
            "电话1 3 8 0 0 1 3 8 0 0 0。"
        );
        // IP（点分段，状态查询的话术）
        assert_eq!(
            expand_digit_chains("连上了，地址192.168.0.166。"),
            "连上了，地址1 9 2 1 6 8 0 1 6 6。"
        );
        // 空格分段同样成链
        assert_eq!(
            expand_digit_chains("138 0013 8000"),
            "1 3 8 0 0 1 3 8 0 0 0"
        );
        // 短链不动：数量/年份/小数/版本号交给前端按数读
        assert_eq!(expand_digit_chains("找到3个网络"), "找到3个网络");
        assert_eq!(expand_digit_chains("2026年"), "2026年");
        assert_eq!(expand_digit_chains("3.14"), "3.14");
        assert_eq!(expand_digit_chains("v1.2.3"), "v1.2.3");
        // 「第 3 章」：空格后随数字才算链内，两组不相粘
        assert_eq!(expand_digit_chains("第3章 第5节"), "第3章 第5节");
        // 链前分隔不吞：空格留在原位
        assert_eq!(expand_digit_chains("验证码 654321"), "验证码 6 5 4 3 2 1");
    }

    #[test]
    fn pcm_has_signal_rejects_silence() {
        assert!(!pcm_has_signal(&[0, 0, 0, 0, 1, 0])); // 1 < 64
        let loud = 1000i16.to_le_bytes();
        assert!(pcm_has_signal(&[0, 0, loud[0], loud[1]]));
        // Cold aDSP all-zero stream detection (positive & negative)
        assert!(is_all_zero_pcm(&[0u8; 64]));
        assert!(!is_all_zero_pcm(&[]));
        assert!(!is_all_zero_pcm(&[0, 0, 1, 0]));
    }

    #[test]
    fn asr_text_ok_keeps_chinese_drops_english_shards() {
        assert!(asr_text_ok("你好。"));
        assert!(asr_text_ok("好"));
        assert!(!asr_text_ok("。"));
        assert!(!asr_text_ok("嗯。"));
        assert!(!asr_text_ok("啊"));
        assert!(!asr_text_ok("I."));
        assert!(!asr_text_ok("Oh."));
        assert!(!asr_text_ok("The."));
        assert!(!asr_text_ok(""));
    }

    #[test]
    fn preprocess_for_asr_boosts_quiet_speech_strips_dc_and_rejects_silence() {
        // Positive: 2.0s 48kHz buffer with 0.6s quiet 1kHz speech in [0.7s..1.3s]
        // (amp=400, ~1.2% peak + huge +2000 DC offset) must be HPF'd (DC removed),
        // downsampled to 16kHz, silence-trimmed well below 2.0s, and AGC-boosted cleanly.
        let sr = 48_000usize;
        let total = sr * 2;
        let mut raw = Vec::with_capacity(total * 2);
        for i in 0..total {
            let t = i as f32 / sr as f32;
            let tone = if (0.7..1.3).contains(&t) {
                (2.0 * std::f32::consts::PI * 1000.0 * t).sin() * 400.0
            } else {
                0.0
            };
            let s = (2000.0 + tone).clamp(-32767.0, 32767.0) as i16;
            raw.extend_from_slice(&s.to_le_bytes());
        }
        let (clean, out_rate) = preprocess_for_asr(&raw, 48_000, 1).expect("quiet speech kept");
        assert_eq!(out_rate, 16_000);
        let samples: Vec<f32> = clean
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32)
            .collect();
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        let rms = (samples.iter().map(|&x| x * x).sum::<f32>() / samples.len() as f32).sqrt();
        assert!(mean.abs() < 120.0, "DC offset not removed: mean={mean}");
        assert!(rms > 2500.0, "quiet speech not boosted: rms={rms}");
        assert!(
            samples.len() < 20_000,
            "leading/trailing silence not trimmed from 2.0s (32k): len={}",
            samples.len()
        );

        // Negative: pure near-silence noise floor (amp=10) must be rejected as None
        let quiet = vec![10i16.to_le_bytes(); sr / 2].concat();
        assert!(preprocess_for_asr(&quiet, 48_000, 1).is_none());
    }

    #[test]
    fn tidy_asr_text_fixes_homophones_fillers_and_custom_hotwords() {
        let dir = std::env::temp_dir().join(format!("baize-hotwords-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let hw = dir.join("voice-hotwords.txt");
        fs::write(&hw, "# comment\n大纲=太史公大纲\n短剧产线\n").unwrap();

        // Real Pixel 5 SenseVoice slips from 2026-12-26 logs
        assert_eq!(
            tidy_asr_text_with_file("<|zh|><|NEUTRAL|>嗯，把基面换成禅艺大师中。", Some(&hw)),
            "把界面换成禅意大时钟。"
        );
        assert_eq!(
            tidy_asr_text_with_file("那个，做一个速读游戏。", Some(&hw)),
            "做一个数独游戏。"
        );
        // Real Pixel 5 SenseVoice slips from 2026-12-26 20:40 logs ("数独" -> 速度游戏 / 速读 / 数读 / 九宫格...速读)
        assert_eq!(
            tidy_asr_text_with_file("做一个速度游戏。", Some(&hw)),
            "做一个数独游戏。"
        );
        assert_eq!(tidy_asr_text_with_file("速读。", Some(&hw)), "数独。");
        assert_eq!(tidy_asr_text_with_file("数读。", Some(&hw)), "数独。");
        assert_eq!(
            tidy_asr_text_with_file("读就是九宫格小游戏的那个速读。", Some(&hw)),
            "读就是九宫格小游戏的那个数独。"
        );
        assert_eq!(
            tidy_asr_text_with_file("打开速读", Some(&hw)),
            "打开数独"
        );
        // Negative: speed-reading phrase in non-sudoku context must NOT be clobbered
        assert_eq!(
            tidy_asr_text_with_file("切换到速读训练模式", Some(&hw)),
            "切换到速读训练模式"
        );
        assert_eq!(
            tidy_asr_text_with_file("把姿势放大一点点。", Some(&hw)),
            "把字号放大一点点。"
        );
        // Custom mapping + 3/4-char fuzzy hotword snap (3/4 = 75%)
        assert_eq!(
            tidy_asr_text_with_file("看一下大纲和短剧产现", Some(&hw)),
            "看一下太史公大纲和短剧产线"
        );
        // Negative: ordinary unrelated sentence stays untouched
        assert_eq!(
            tidy_asr_text_with_file("今天天津天气怎么样？", Some(&hw)),
            "今天天津天气怎么样？"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cloud_asr_config_resolves_siliconflow_groq_and_respects_local_override() {
        let mut vcfg = crate::wake::VoiceConfig::default();

        // Auto picks SiliconFlow when SILICONFLOW_API_KEY is present
        let sf = CloudAsrConfig::resolve_with_env(&vcfg, |k| match k {
            "SILICONFLOW_API_KEY" => Some("sf-test-key".into()),
            _ => None,
        })
        .expect("siliconflow auto resolved");
        assert_eq!(sf.provider, "siliconflow");
        assert_eq!(sf.url, SILICONFLOW_ASR_URL);
        assert_eq!(sf.model, SILICONFLOW_ASR_MODEL);

        // Auto picks Groq when only GROQ_API_KEY is present
        let gq = CloudAsrConfig::resolve_with_env(&vcfg, |k| match k {
            "GROQ_API_KEY" => Some("gsk-test-key".into()),
            _ => None,
        })
        .expect("groq auto resolved");
        assert_eq!(gq.provider, "groq");
        assert_eq!(gq.url, GROQ_ASR_URL);
        assert_eq!(gq.model, GROQ_ASR_MODEL);

        // Negative: explicit asr_provider = "local" disables cloud even if keys exist
        vcfg.asr_provider = "local".into();
        assert!(CloudAsrConfig::resolve_with_env(&vcfg, |k| match k {
            "SILICONFLOW_API_KEY" => Some("sf-test-key".into()),
            _ => None,
        })
        .is_none());

        // Negative: auto with no keys returns None (graceful local fallback)
        vcfg.asr_provider = "auto".into();
        assert!(CloudAsrConfig::resolve_with_env(&vcfg, |_| None).is_none());

        // Positive: when BOTH SiliconFlow and Groq keys exist in auto mode, chain includes both for failover!
        let chain = CloudAsrConfig::resolve_chain_with_env(&vcfg, |k| match k {
            "SILICONFLOW_API_KEY" => Some("sf-key".into()),
            "GROQ_API_KEY" => Some("gsk-key".into()),
            _ => None,
        });
        assert_eq!(chain.len(), 2);
        assert_eq!(chain[0].provider, "siliconflow");
        assert_eq!(chain[1].provider, "groq");
    }

    #[test]
    fn cloud_asr_multipart_roundtrip_positive_and_negative_http_error() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let wav = wav_wrap(&vec![0u8; 3200], 16_000, 1);
        let secret = "sk-super-secret-do-not-leak";

        // 1. Positive: real local HTTP server accepts multipart POST and returns {"text": "..."}
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            // Read headers + body until Content-Length satisfied
            let mut content_len = 0usize;
            let mut hdr_end = None;
            while let Ok(n) = s.read(&mut buf) {
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
                if hdr_end.is_none() {
                    if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        hdr_end = Some(pos + 4);
                        let hdr_s = String::from_utf8_lossy(&req[..pos]);
                        for line in hdr_s.lines() {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    content_len = v.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                    }
                }
                if let Some(he) = hdr_end {
                    if req.len() >= he + content_len {
                        break;
                    }
                }
            }
            let req_str = String::from_utf8_lossy(&req);
            let req_low = req_str.to_ascii_lowercase();
            assert!(req_str.contains("POST /v1/audio/transcriptions HTTP/1.1"));
            assert!(req_low.contains("authorization: bearer sk-super-secret-do-not-leak"));
            assert!(req_low.contains("multipart/form-data; boundary="));
            assert!(req_str.contains("FunAudioLLM/SenseVoiceSmall"));
            assert!(req_str.contains("filename=\"audio.wav\""));
            let resp_body = r#"{"text":"帮我安装 Claude Code"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_body.len(),
                resp_body
            );
            let _ = s.write_all(resp.as_bytes());
        });

        let cfg = CloudAsrConfig {
            provider: "siliconflow".into(),
            url: format!("http://{addr}/v1/audio/transcriptions"),
            model: SILICONFLOW_ASR_MODEL.into(),
            api_key: secret.into(),
            language: "zh".into(),
        };
        let text = cloud_asr(&wav, &cfg, "小白泽").expect("cloud_asr succeeded");
        assert_eq!(text, "帮我安装 Claude Code");
        srv.join().unwrap();

        // 2. Negative: HTTP 401 returns Err AND scrubs secret from error message
        let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let srv2 = std::thread::spawn(move || {
            let (mut s, _) = listener2.accept().unwrap();
            let mut tmp = [0u8; 1024];
            let _ = s.read(&mut tmp);
            let body = r#"{"error":"invalid token sk-super-secret-do-not-leak"}"#;
            let resp = format!(
                "HTTP/1.1 401 Unauthorized\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes());
        });
        let cfg2 = CloudAsrConfig {
            url: format!("http://{addr2}/v1/audio/transcriptions"),
            ..cfg
        };
        let err = cloud_asr(&wav, &cfg2, "小白泽").unwrap_err();
        assert!(err.contains("http 401"), "unexpected err: {err}");
        assert!(!err.contains(secret), "secret leaked in error: {err}");
        srv2.join().unwrap();
    }

    #[test]
    fn lazy_local_voice_warm_policy_and_idle_reap() {
        let mut cfg = crate::wake::VoiceConfig::default();
        cfg.mode = crate::wake::VoiceMode::Ptt;
        cfg.auto_speak = false;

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
}
