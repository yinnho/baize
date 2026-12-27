//! Pure PCM / WAV / FIR resampling and ASR frontend DSP primitives for `aginx-voice`.
//!
//! Zero network or child-process dependencies: handles DC/high-pass filtering, 48k→16k
//! downsampling, silence trimming + AGC, RIFF/WAV framing, Blackman-windowed FIR resampling,
//! and anti-buzz speaker lowpass filtering.

/// mono S16 → 播放声道布局（D14：行为开关 [quirks] playback_dup_mono，
/// 槽数 = [audio] playback_channels）。true：每样本复制进全部声道槽
/// （L=R 铁律，收据见 speak() 注）；false：单声道后端原样直写。两处
/// TTS 落盘点（brain speak / 本地 stage_wav）共用，行为必须一致。
pub(crate) fn dup_to_playback(mono: &[u8]) -> Vec<u8> {
    let p = hwd::load_or_exit();
    let n = p.audio.playback_channels as usize;
    if !p.quirks.playback_dup_mono || n <= 1 {
        return mono.to_vec();
    }
    let mut out = Vec::with_capacity(mono.len() * n);
    for s in mono.as_chunks::<2>().0 {
        for _ in 0..n {
            out.extend_from_slice(s);
        }
    }
    out
}

pub(crate) fn is_all_zero_pcm(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(|&b| b == 0)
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
        .clamp(1.0, 16.0);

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

pub(crate) fn pcm_has_signal(raw: &[u8]) -> bool {
    raw.as_chunks::<2>().0.iter().any(|c| {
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
pub(crate) fn lowpass(raw: &[u8], rate: u32, cutoff: f64) -> Vec<u8> {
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


#[cfg(test)]
mod tests {
    use super::*;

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
                .as_chunks::<2>().0.iter()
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
                .flat_map(|i| {
                    let v = (8000.0
                        * (2.0 * std::f64::consts::PI * f * i as f64 / rate as f64).sin())
                        as i16;
                    v.to_le_bytes().to_vec()
                })
                .collect::<Vec<u8>>()
        };
        let out = lowpass(&sine(12_000.0, 1000), rate, 7_500.0);
        let s: Vec<i16> = out
            .as_chunks::<2>().0.iter()
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        let hf_peak = s[200..800].iter().map(|v| v.abs()).max().unwrap();
        assert!(hf_peak < 80, "12k leaked through: {hf_peak}");
        let out = lowpass(&sine(440.0, 1000), rate, 7_500.0);
        let s: Vec<i16> = out
            .as_chunks::<2>().0.iter()
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        let sp_peak = s[200..800].iter().map(|v| v.abs()).max().unwrap();
        assert!((sp_peak - 8000).abs() < 200, "440 attenuated: {sp_peak}");
        // 长度不变（原地替换滤波，不动帧结构）
        assert_eq!(out.len(), 2000);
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
            .as_chunks::<2>().0.iter()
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

}
