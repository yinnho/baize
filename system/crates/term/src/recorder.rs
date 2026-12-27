//! Zero-stall async NEON JPEG screen recorder controlled by `/run/aginx-term.rec`.
//!
//! Stream format: `b"AGXREC01"` header followed by repeated
//! `[u32 LE elapsed_ms, u32 LE jpeg_len, jpeg_bytes]` frames.

use std::time::{Duration, Instant};

struct ActiveRec {
    tx: std::sync::mpsc::SyncSender<(u32, Vec<u32>)>,
    handle: std::thread::JoinHandle<(u32, u32)>,
    started: Instant,
    last_push: Instant,
    out_path: String,
}

pub struct ScreenRecorder {
    active: Option<ActiveRec>,
    last_check: Instant,
}

impl ScreenRecorder {
    pub fn new() -> Self {
        Self {
            active: None,
            last_check: Instant::now() - Duration::from_secs(1),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub fn start(&mut self, out_path: &str, w: usize, h: usize, pitch: usize) -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::io::BufWriter::with_capacity(256 * 1024, std::fs::File::create(out_path)?);
        f.write_all(b"AGXREC01")?;
        let (tx, rx) = std::sync::mpsc::sync_channel::<(u32, Vec<u32>)>(3);
        let handle = std::thread::Builder::new()
            .name("aginx-rec".into())
            .spawn(move || {
                let mut frames = 0u32;
                let mut last_ms = 0u32;
                while let Ok((ms, buf)) = rx.recv() {
                    if let Some(jpg) = aginx_img::encode_xrgb_jpeg(&buf, w as u32, h as u32, pitch, 88) {
                        if f.write_all(&ms.to_le_bytes()).is_err()
                            || f.write_all(&(jpg.len() as u32).to_le_bytes()).is_err()
                            || f.write_all(&jpg).is_err()
                        {
                            break;
                        }
                        frames += 1;
                        last_ms = ms;
                    }
                }
                let _ = f.flush();
                (frames, last_ms)
            })?;
        let now = Instant::now();
        self.active = Some(ActiveRec {
            tx,
            handle,
            started: now,
            last_push: now - Duration::from_secs(1),
            out_path: out_path.to_string(),
        });
        Ok(())
    }

    pub fn stop(&mut self) -> Option<(String, u32, u32)> {
        let rec = self.active.take()?;
        drop(rec.tx);
        let (frames, last_ms) = rec.handle.join().unwrap_or((0, 0));
        Some((rec.out_path, frames, last_ms))
    }

    pub fn push_frame(&mut self, buf: &[u32], min_gap_ms: u64) {
        if let Some(rec) = self.active.as_mut() {
            if rec.last_push.elapsed() >= Duration::from_millis(min_gap_ms) {
                let ms = rec.started.elapsed().as_millis().min(u32::MAX as u128) as u32;
                if rec.tx.try_send((ms, buf.to_vec())).is_ok() {
                    rec.last_push = Instant::now();
                }
            }
        }
    }

    pub fn poll_control(&mut self, w: usize, h: usize, pitch: usize) {
        if self.active.is_none() && self.last_check.elapsed() < Duration::from_millis(80) {
            return;
        }
        self.last_check = Instant::now();
        let ctl = std::path::Path::new("/run/aginx-term.rec");
        if ctl.exists() {
            if self.active.is_none() {
                let raw = std::fs::read_to_string(ctl).unwrap_or_default();
                let path = raw.trim();
                let out_path = if path.is_empty() {
                    "/tmp/aginx-rec.bin"
                } else {
                    path
                };
                let _ = std::fs::remove_file("/run/aginx-term.rec.done");
                match self.start(out_path, w, h, pitch) {
                    Ok(()) => eprintln!("aginx-term: rec started -> {out_path}"),
                    Err(e) => {
                        eprintln!("aginx-term: rec start failed ({out_path}): {e}");
                        let _ = std::fs::remove_file(ctl);
                    }
                }
            }
        } else if let Some((out_path, frames, last_ms)) = self.stop() {
            eprintln!("aginx-term: rec stopped -> {out_path} ({frames} frames, {last_ms}ms)");
            let _ = std::fs::write(
                "/run/aginx-term.rec.done",
                format!("path={out_path}\nframes={frames}\nms={last_ms}\n"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_recorder_emits_framed_jpeg_stream_and_rejects_bad_path() {
        let mut rec = ScreenRecorder::new();
        // Negative: unwritable directory fails cleanly without activating
        assert!(rec.start("/nonexistent-dir-baize/out.bin", 16, 12, 16).is_err());
        assert!(!rec.is_active());

        // Positive: writes AGXREC01 header + valid JPEG frame records and flushes on stop
        let path = std::env::temp_dir().join(format!("baize-rec-test-{}.bin", std::process::id()));
        let path_s = path.to_string_lossy().to_string();
        rec.start(&path_s, 16, 12, 16).expect("start rec");
        assert!(rec.is_active());
        let frame = vec![0x0033_6699u32; 16 * 12];
        rec.push_frame(&frame, 0);
        let (_, frames, _) = rec.stop().expect("stop rec");
        assert_eq!(frames, 1);
        let data = std::fs::read(&path).expect("read stream");
        assert!(data.starts_with(b"AGXREC01"));
        let jpg_len = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
        assert_eq!(data.len(), 16 + jpg_len);
        assert!(data[16..].starts_with(&[0xFF, 0xD8]));
        let _ = std::fs::remove_file(&path);
    }
}
