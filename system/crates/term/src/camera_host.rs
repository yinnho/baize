//! Built-in Camera (`app-camera`) hardware host bridge for `aginx-term`.
//!
//! Manages the `/usr/bin/aginx-cam-shot` child lifecycle, rear/ultrawide/front lens routing,
//! tap-to-focus ROI (`SIGUSR1`), full-resolution denoised capture (`SIGUSR2`), and strict
//! hardware release on exit.

use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};

use baize_common::jianmu;
use serde_json::{json, Value};

pub const CAMERA_PREVIEW_JPG: &str = "/run/aginx-camera/preview.jpg";
pub const CAMERA_CAPTURE_JPG: &str = "/run/aginx-camera/capture.jpg";
pub const CAMERA_AF_STATE: &str = "/run/aginx-camera/af.state";
pub const CAMERA_AF_ROI: &str = "/run/aginx-camera/af.roi";
pub const CAMERA_LOG_PATH: &str = "/run/aginx-camera/cam.log";

static CAMERA_CHILD: Mutex<Option<Child>> = Mutex::new(None);

/// Stop any active in-app camera stream cleanly (`SIGTERM` + grace) so camera hardware
/// is unconditionally released when leaving `app-camera`.
pub fn camera_stop() {
    if let Ok(mut guard) = CAMERA_CHILD.lock()
        && let Some(mut child) = guard.take() {
            let pid = child.id() as i32;
            if unsafe { libc::kill(pid, libc::SIGTERM) } == 0 {
                let deadline = std::time::Instant::now() + Duration::from_millis(1500);
                while std::time::Instant::now() < deadline {
                    match child.try_wait() {
                        Ok(Some(_)) => break,
                        Ok(None) => std::thread::sleep(Duration::from_millis(60)),
                        Err(_) => break,
                    }
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    let _ = fs::remove_file(CAMERA_PREVIEW_JPG);
    let _ = fs::remove_file(CAMERA_CAPTURE_JPG);
    let _ = fs::remove_file(CAMERA_AF_STATE);
    let _ = fs::remove_file(CAMERA_AF_ROI);
}

/// Build the per-lens argv for `/usr/bin/aginx-cam-shot` in the built-in Camera app.
/// - `"rear"`: slot 0 IMX363 `--slowrear` (true 30fps, 1.5x brighter CIT, 0 congestion) + CAF/tap-AF
/// - `"uw"`: slot 1 IMX481 fixed-focus ultrawide (NO `--af-scan`, 0 CCI NACKs)
/// - `"front"`: slot 2 IMX355 selfie (`--rot 270 --mirror`, NO `--af-scan`)
pub(crate) fn camera_spawn_args(lens: &str) -> (&'static str, Vec<&'static str>) {
    let norm = match lens.trim() {
        "uw" => "uw",
        "front" => "front",
        _ => "rear",
    };
    let mut args = vec!["--stream"];
    match norm {
        "uw" => {
            args.extend_from_slice(&["--uw", "--rot", "90"]);
        }
        "front" => {
            args.extend_from_slice(&["--front", "--rot", "270", "--mirror"]);
        }
        _ => {
            args.extend_from_slice(&[
                "--rear",
                "--slowrear",
                "--rot",
                "90",
                "--af-scan",
                "--af-grace",
                "6",
                "--af-state",
                CAMERA_AF_STATE,
                "--af-roi",
                CAMERA_AF_ROI,
            ]);
        }
    }
    args.extend_from_slice(&[
        "--forever",
        "--aec",
        "--jpeg",
        "--jpeg-every-ms",
        "180",
        "--preview",
        "720",
        "--vf-window",
        "4",
        "--nr",
        "3:3:2:2",
        "--aspect",
        "1080:1440", // D14-exempt: 3:4 portrait photo capture resolution
        "--jpeg-out",
        CAMERA_PREVIEW_JPG,
        "--capture-out",
        CAMERA_CAPTURE_JPG,
        "--quiet",
    ]);
    (norm, args)
}

/// Start live camera preview stream (`lens`: `"rear"`, `"uw"`, or `"front"`) via `/usr/bin/aginx-cam-shot`.
pub fn camera_start(lens: &str) -> Result<Value, String> {
    camera_stop();
    let (norm, args) = camera_spawn_args(lens);
    let preview_p = Path::new(CAMERA_PREVIEW_JPG);
    if let Some(parent) = preview_p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if norm != "rear" {
        let _ = fs::write(CAMERA_AF_STATE, "fixed\n");
    }
    let log_file = fs::File::create(CAMERA_LOG_PATH).ok();
    let stdout_cfg = log_file
        .as_ref()
        .and_then(|f| f.try_clone().ok())
        .map_or_else(Stdio::null, Stdio::from);
    let stderr_cfg = log_file.map_or_else(Stdio::null, Stdio::from);

    let mut cmd = Command::new("/usr/bin/aginx-cam-shot");
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(stdout_cfg)
        .stderr(stderr_cfg);
    let child = cmd.spawn().map_err(|e| format!("启动相机失败：{e}"))?;
    if let Ok(mut guard) = CAMERA_CHILD.lock() {
        *guard = Some(child);
    }
    Ok(json!({ "ok": true, "lens": norm }))
}

/// Trigger instant tap-to-focus (`SIGUSR1`) on the active camera process (rear main AF).
/// Optional `(nx, ny)` in `[0..1]` writes a normalized portrait screen ROI to `CAMERA_AF_ROI`.
pub fn camera_focus(nx: Option<f64>, ny: Option<f64>) -> Result<Value, String> {
    if let (Some(x), Some(y)) = (nx, ny) {
        if x.is_finite() && y.is_finite() {
            let cx = x.clamp(0.1, 0.9);
            let cy = y.clamp(0.1, 0.9);
            let _ = fs::write(CAMERA_AF_ROI, format!("{cx:.3} {cy:.3}\n"));
        }
    } else {
        let _ = fs::remove_file(CAMERA_AF_ROI);
    }
    if let Ok(guard) = CAMERA_CHILD.lock()
        && let Some(child) = guard.as_ref() {
            let pid = child.id() as i32;
            unsafe {
                libc::kill(pid, libc::SIGUSR1);
            }
            return Ok(json!({ "ok": true }));
        }
    Err("相机未运行".into())
}

fn file_mtime_ms(p: &Path) -> u64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Read the latest preview JPEG frame if newer than `since_ms`, plus live AF status.
pub fn camera_frame(since_ms: u64) -> Value {
    let af_state = fs::read_to_string(CAMERA_AF_STATE)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let p = Path::new(CAMERA_PREVIEW_JPG);
    let mtime_ms = file_mtime_ms(p);
    if mtime_ms == 0 || mtime_ms <= since_ms {
        return json!({ "changed": false, "ts_ms": mtime_ms, "af_state": af_state });
    }
    let Ok(bytes) = fs::read(p) else {
        return json!({ "changed": false, "ts_ms": since_ms, "af_state": af_state });
    };
    if bytes.len() < 1024 || !bytes.starts_with(&[0xFF, 0xD8]) {
        return json!({ "changed": false, "ts_ms": since_ms, "af_state": af_state });
    }
    let b64 = jianmu::base64_encode(&bytes);
    json!({
        "changed": true,
        "ts_ms": mtime_ms,
        "af_state": af_state,
        "data_url": format!("data:image/jpeg;base64,{b64}"),
    })
}

/// Capture a full-resolution denoised q92 still via `SIGUSR2` -> `/run/aginx-camera/capture.jpg`
/// (with graceful fallback to the live preview JPEG) and save into `/home/photos/cam_<ts>_<seq>.jpg`.
pub fn camera_capture(home: &Path) -> Result<Value, String> {
    let cap_p = Path::new(CAMERA_CAPTURE_JPG);
    let _ = fs::remove_file(cap_p);
    let mut signaled = false;
    if let Ok(guard) = CAMERA_CHILD.lock()
        && let Some(child) = guard.as_ref() {
            let pid = child.id() as i32;
            if unsafe { libc::kill(pid, libc::SIGUSR2) } == 0 {
                signaled = true;
            }
        }
    let mut hq_bytes: Option<Vec<u8>> = None;
    if signaled {
        let deadline = std::time::Instant::now() + Duration::from_millis(1400);
        while std::time::Instant::now() < deadline {
            if let Ok(b) = fs::read(cap_p)
                && b.len() >= 1024 && b.starts_with(&[0xFF, 0xD8]) {
                    hq_bytes = Some(b);
                    break;
                }
            std::thread::sleep(Duration::from_millis(35));
        }
    }
    let full_res = hq_bytes.is_some();
    let bytes = match hq_bytes {
        Some(b) => b,
        None => {
            let p = Path::new(CAMERA_PREVIEW_JPG);
            let b = fs::read(p).map_err(|_| "相机尚未出图，请稍候一秒再拍".to_string())?;
            if b.len() < 1024 || !b.starts_with(&[0xFF, 0xD8]) {
                return Err("当前帧尚未就绪，请重试".into());
            }
            b
        }
    };
    let (saved_path, filename) = jianmu::save_system_photo(home, "cam", &bytes)?;
    let (ui_bytes, ui_w, ui_h) =
        match aginx_img::encode_jpeg_thumb_sized(&bytes, 1080, 1600, 82, false) { // D14-exempt: full-HD preview cap
            Some(t) if !t.bytes.is_empty() => (t.bytes, t.w, t.h),
            _ => (bytes.clone(), 1080, 1440), // D14-exempt: 3:4 portrait fallback dims
        };
    let thumb_url = aginx_img::encode_jpeg_thumb_sized(&bytes, 160, 160, 76, true)
        .map(|t| format!("data:image/jpeg;base64,{}", jianmu::base64_encode(&t.bytes)))
        .unwrap_or_default();
    let b64 = jianmu::base64_encode(&ui_bytes);
    Ok(json!({
        "ok": true,
        "full_res": full_res,
        "name": filename,
        "path": saved_path.to_string_lossy(),
        "size": bytes.len(),
        "width": ui_w,
        "height": ui_h,
        "data_url": format!("data:image/jpeg;base64,{b64}"),
        "thumb_data_url": thumb_url,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_spawn_args_isolates_af_to_rear_and_enables_front_mirror() {
        let (r_lens, r_args) = camera_spawn_args("rear");
        assert_eq!(r_lens, "rear");
        assert!(r_args.contains(&"--slowrear"));
        assert!(r_args.contains(&"--af-scan"));
        assert!(r_args.contains(&"--capture-out"));

        let (u_lens, u_args) = camera_spawn_args("uw");
        assert_eq!(u_lens, "uw");
        assert!(u_args.contains(&"--uw"));
        assert!(!u_args.contains(&"--af-scan"), "UW is fixed-focus and must never run AF");

        let (f_lens, f_args) = camera_spawn_args("front");
        assert_eq!(f_lens, "front");
        assert!(f_args.contains(&"--front"));
        assert!(f_args.contains(&"--mirror"));
        assert!(f_args.contains(&"270"));
        assert!(!f_args.contains(&"--af-scan"), "Front is fixed-focus and must never run AF");
    }
}
