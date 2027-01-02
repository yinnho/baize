//! Pure-Rust on-device Douyin video speech transcription (`symphonia` MP4/AAC decode →
//! 16 kHz mono 16-bit PCM WAV chunks → Pixel 5 offline `/var/bin/aginx-asr`).
//!
//! Zero `ffmpeg` dependency, zero cloud ASR cost, 100% private on-device!

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, bail, Context, Result};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

const TARGET_SAMPLE_RATE: u32 = 16_000;
const CHUNK_SECS: usize = 45;
const MAX_TRANSCRIBE_SECS: usize = 8 * 60; // Cap at first 8 minutes to stay snappy on phone CPU

fn resolve_asr_bin() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("BAIZE_ASR_BIN")
        && !p.trim().is_empty()
    {
        let pb = PathBuf::from(p.trim());
        if pb.is_file() {
            return Some(pb);
        }
    }
    for cand in ["/var/bin/aginx-asr", "/usr/bin/aginx-asr"] {
        let p = Path::new(cand);
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    None
}

/// Linear resample mono `f32` samples from `src_rate` to `dst_rate` (16 kHz) and convert to `i16`.
fn resample_mono_to_i16(mono: &[f32], src_rate: u32, dst_rate: u32) -> Vec<i16> {
    if mono.is_empty() || src_rate == 0 || dst_rate == 0 {
        return Vec::new();
    }
    if src_rate == dst_rate {
        return mono
            .iter()
            .map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
            .collect();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((mono.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos as usize;
        let frac = (pos - idx as f64) as f32;
        let a = mono[idx.min(mono.len() - 1)];
        let b = mono[(idx + 1).min(mono.len() - 1)];
        let sample = a + (b - a) * frac;
        out.push((sample.clamp(-1.0, 1.0) * 32767.0) as i16);
    }
    out
}

/// Write a standard 16-bit PCM mono WAV file.
fn write_pcm16_wav(path: &Path, sample_rate: u32, samples: &[i16]) -> Result<()> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let byte_rate = sample_rate * 2;
    let mut f = File::create(path)?;
    f.write_all(b"RIFF")?;
    f.write_all(&riff_size.to_le_bytes())?;
    f.write_all(b"WAVE")?;
    f.write_all(b"fmt ")?;
    f.write_all(&16u32.to_le_bytes())?; // PCM fmt chunk size
    f.write_all(&1u16.to_le_bytes())?; // AudioFormat = PCM
    f.write_all(&1u16.to_le_bytes())?; // NumChannels = 1 (mono)
    f.write_all(&sample_rate.to_le_bytes())?;
    f.write_all(&byte_rate.to_le_bytes())?;
    f.write_all(&2u16.to_le_bytes())?; // BlockAlign = 2
    f.write_all(&16u16.to_le_bytes())?; // BitsPerSample = 16
    f.write_all(b"data")?;
    f.write_all(&data_bytes.to_le_bytes())?;
    let mut raw = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        raw.extend_from_slice(&s.to_le_bytes());
    }
    f.write_all(&raw)?;
    f.flush()?;
    Ok(())
}

/// Decode an MP4/M4A/MP3 audio track completely in pure Rust into 16 kHz mono `i16` PCM samples
/// (capped cleanly at `MAX_TRANSCRIBE_SECS`).
pub fn decode_audio_to_16k_mono(media_path: &Path) -> Result<(Vec<i16>, bool)> {
    let file = File::open(media_path)
        .with_context(|| format!("打开视频文件失败：{}", media_path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = media_path.extension().and_then(|s| s.to_str()) {
        hint.with_extension(ext);
    } else {
        hint.with_extension("mp4");
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .context("解析视频容器失败（请确认 MP4 完整）")?;
    let mut format = probed.format;

    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some())
        .or_else(|| {
            format
                .tracks()
                .iter()
                .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        })
        .ok_or_else(|| anyhow!("该视频未包含可解码的音轨"))?;

    let track_id = track.id;
    let src_rate = track.codec_params.sample_rate.unwrap_or(44_100);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .context("初始化纯 Rust 音频解码器失败")?;

    let max_out_samples = MAX_TRANSCRIBE_SECS * (TARGET_SAMPLE_RATE as usize);
    let mut mono_16k: Vec<i16> = Vec::new();
    let mut truncated = false;
    let mut sbuf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(ref e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let spec = *decoded.spec();
        let ch = spec.channels.count().max(1);
        let rate = spec.rate.max(src_rate);

        let buf = sbuf.get_or_insert_with(|| SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
        if buf.capacity() < decoded.capacity() * ch {
            *buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        let interleaved = buf.samples();

        let frames = interleaved.len() / ch;
        let mut mono_f32 = Vec::with_capacity(frames);
        for f in 0..frames {
            let mut sum = 0.0f32;
            for c in 0..ch {
                sum += interleaved[f * ch + c];
            }
            mono_f32.push(sum / ch as f32);
        }
        let chunk_16k = resample_mono_to_i16(&mono_f32, rate, TARGET_SAMPLE_RATE);
        mono_16k.extend_from_slice(&chunk_16k);
        if mono_16k.len() >= max_out_samples {
            mono_16k.truncate(max_out_samples);
            truncated = true;
            break;
        }
    }

    if mono_16k.is_empty() {
        bail!("音频解码后为空（该视频可能是无声视频）");
    }
    Ok((mono_16k, truncated))
}

/// Extract verbatim spoken Chinese transcript from a local MP4 video using pure-Rust `symphonia`
/// decoding + Pixel 5's built-in offline `/var/bin/aginx-asr`.
pub fn transcribe_mp4(media_path: &Path) -> Result<(String, String)> {
    let Some(asr_bin) = resolve_asr_bin() else {
        bail!("本机未找到离线语音识别引擎 `/var/bin/aginx-asr`（仅在白泽手机设备上内置）");
    };
    let (pcm16k, truncated) = decode_audio_to_16k_mono(media_path)?;

    let chunk_samples = CHUNK_SECS * (TARGET_SAMPLE_RATE as usize);
    let pid = std::process::id();
    let mut segments: Vec<String> = Vec::new();

    struct TempFileGuard(PathBuf);
    impl Drop for TempFileGuard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    for (idx, chunk) in pcm16k.chunks(chunk_samples).enumerate() {
        if chunk.len() < (TARGET_SAMPLE_RATE as usize) / 4 {
            continue;
        }
        let wav_path = std::env::temp_dir().join(format!("baize-dy-asr-{pid}-{idx}.wav"));
        let _wav_guard = TempFileGuard(wav_path.clone());
        write_pcm16_wav(&wav_path, TARGET_SAMPLE_RATE, chunk)?;
        let out = Command::new(&asr_bin).arg(&wav_path).output();
        drop(_wav_guard);
        match out {
            Ok(o) if o.status.success() => {
                let text = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if !text.is_empty() {
                    segments.push(text);
                }
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                if segments.is_empty() {
                    bail!("aginx-asr 识别失败：{}", err.trim());
                }
            }
            Err(e) => {
                if segments.is_empty() {
                    bail!("调用 aginx-asr 失败：{e}");
                }
            }
        }
    }

    if segments.is_empty() {
        bail!("未识别出有效人声口播（可能是纯音乐或背景音视频）");
    }
    let mut joined = segments.join("\n");
    if truncated {
        joined.push_str("\n\n（注：视频较长，以上为前 8 分钟完整口播逐字稿）");
    }
    Ok((joined, "aginx-asr (sherpa-onnx offline)".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_valid_16khz_mono_wav_and_resamples_cleanly() {
        let src: Vec<f32> = (0..4800).map(|i| ((i as f32) * 0.01).sin() * 0.5).collect();
        let dst = resample_mono_to_i16(&src, 48_000, 16_000);
        assert_eq!(dst.len(), 1600);

        let wav = std::env::temp_dir().join(format!("baize-dy-wav-test-{}.wav", std::process::id()));
        write_pcm16_wav(&wav, 16_000, &dst).unwrap();
        let bytes = fs::read(&wav).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 16_000);
        assert_eq!(bytes.len(), 44 + dst.len() * 2);
        let _ = fs::remove_file(&wav);
    }
}
