//! Runtime IPC state files under `/run/aginx-voice/` connecting `aginx-voice` and `aginx-term`:
//! - `phone_ui`: heartbeat written by `aginx-term` while Phone Shell is live.
//! - `state`: live voice mode/state/wake_word JSON for Web Desktop voice indicators.
//! - `heard` / `speak`: ASR transcript handoff & TTS playback requests.
//! - `dictate` / `dictated`: keyboard microphone pure dictation.
//! - `vol_hud`: hardware Volume+/Volume- toast event for `aginx-term`.
//! - `face`: legacy status line for `--face` CLI inspection.

use serde::Serialize;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const FACE_DIR: &str = "/run/aginx-voice";
pub const FACE_FILE: &str = "/run/aginx-voice/face";
/// Screen voice-hold marker: present while holding the Web Desktop voice trigger.
pub const HOLD_FILE: &str = "/run/aginx-voice/hold";
/// Keyboard dictation trigger: present while recording pure text for the active input box.
pub const DICTATE_FILE: &str = "/run/aginx-voice/dictate";
/// Keyboard dictation result JSON (`{"seq":..,"text":"..."}` or `{"seq":..,"error":"..."}`).
pub const DICTATED_FILE: &str = "/run/aginx-voice/dictated";
/// Phone Shell heartbeat file refreshed by `aginx-term` every ~10s.
pub const PHONE_UI_FILE: &str = "/run/aginx-voice/phone_ui";
/// ASR transcript handoff JSON (atomic rename, consumed & deleted by `aginx-term`).
pub const HEARD_FILE: &str = "/run/aginx-voice/heard";
/// Phone Shell TTS playback request (atomic rename, consumed by `aginx-voice`).
pub const SPEAK_FILE: &str = "/run/aginx-voice/speak";
/// Live voice state JSON (`mode` / `state` / `wake_word`).
pub const STATE_FILE: &str = "/run/aginx-voice/state";
/// Volume key OSD notification JSON (`{"seq":..,"vol":56}`) consumed by `aginx-term`.
pub const VOL_HUD_FILE: &str = "/run/aginx-voice/vol_hud";

static BOOT_LINE: Mutex<Option<String>> = Mutex::new(None);
static RESULT_STANDING: Mutex<bool> = Mutex::new(false);
static PENDING: Mutex<bool> = Mutex::new(false);

pub fn set_line(line: Option<&str>) {
    *BOOT_LINE.lock().unwrap() = line.map(str::to_string);
}

pub fn current_line() -> Option<String> {
    BOOT_LINE.lock().unwrap().clone()
}

#[derive(Serialize)]
pub struct FaceDoc {
    pub result: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
}

fn write_doc(result: bool) {
    *RESULT_STANDING.lock().unwrap() = result;
    let _ = fs::create_dir_all(FACE_DIR);
    let doc = FaceDoc {
        result,
        line: BOOT_LINE.lock().unwrap().clone(),
    };
    let tmp = format!("{FACE_FILE}.tmp");
    if let Ok(json) = serde_json::to_vec(&doc)
        && fs::write(&tmp, &json).is_ok()
    {
        let _ = fs::rename(&tmp, FACE_FILE);
    }
}

pub fn write() {
    write_doc(false);
}

pub fn write_result() {
    write_doc(true);
}

pub fn stage_result() {
    *PENDING.lock().unwrap() = true;
}

pub fn flush_pending() {
    let mut p = PENDING.lock().unwrap();
    if *p {
        *p = false;
        write_result();
    }
}

pub fn result_standing() -> bool {
    *RESULT_STANDING.lock().unwrap()
}

pub fn read() -> Option<String> {
    fs::read_to_string(Path::new(FACE_FILE)).ok()
}

pub fn phone_ui_active() -> bool {
    phone_ui_active_at(Path::new(PHONE_UI_FILE), std::time::Duration::from_secs(30))
}

fn phone_ui_active_at(path: &Path, max_age: std::time::Duration) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let Ok(mtime) = meta.modified() else {
        return false;
    };
    mtime.elapsed().map(|age| age <= max_age).unwrap_or(true)
}

fn next_seq() -> u64 {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    ms.saturating_mul(1000).saturating_add(n % 1000)
}

fn write_atomic_json(path: &Path, val: serde_json::Value) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    if let Ok(bytes) = serde_json::to_vec(&val)
        && fs::write(&tmp, &bytes).is_ok()
    {
        let _ = fs::rename(&tmp, path);
    }
}

pub fn write_heard_text(text: &str) {
    write_atomic_json(
        Path::new(HEARD_FILE),
        serde_json::json!({ "seq": next_seq(), "text": text }),
    );
}

pub fn write_heard_error(msg: &str) {
    write_atomic_json(
        Path::new(HEARD_FILE),
        serde_json::json!({ "seq": next_seq(), "error": msg }),
    );
}

pub fn write_dictated_text(text: &str) {
    write_atomic_json(
        Path::new(DICTATED_FILE),
        serde_json::json!({ "seq": next_seq(), "text": text }),
    );
}

pub fn write_dictated_error(msg: &str) {
    write_atomic_json(
        Path::new(DICTATED_FILE),
        serde_json::json!({ "seq": next_seq(), "error": msg }),
    );
}

pub fn clear_dictated() {
    let _ = fs::remove_file(DICTATED_FILE);
}

pub fn write_vol_hud(vol: u8) {
    write_atomic_json(
        Path::new(VOL_HUD_FILE),
        serde_json::json!({ "seq": next_seq(), "vol": vol }),
    );
}

pub fn take_speak_request() -> Option<String> {
    let p = Path::new(SPEAK_FILE);
    if !p.exists() {
        return None;
    }
    let claimed = format!("{SPEAK_FILE}.reading");
    if fs::rename(p, &claimed).is_err() {
        return None;
    }
    let text = fs::read_to_string(&claimed).ok();
    let _ = fs::remove_file(&claimed);
    text.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn clear_speak_request() {
    let _ = fs::remove_file(SPEAK_FILE);
}

static LAST_VOICE_STATE: Mutex<String> = Mutex::new(String::new());

pub fn write_voice_state(mode: &str, state: &str, wake_word: &str) {
    let payload = serde_json::json!({
        "mode": mode,
        "state": state,
        "wake_word": wake_word,
    })
    .to_string();
    {
        let mut last = LAST_VOICE_STATE.lock().unwrap();
        if *last == payload {
            return;
        }
        *last = payload.clone();
    }
    let _ = fs::create_dir_all(FACE_DIR);
    let tmp = format!("{STATE_FILE}.tmp");
    if fs::write(&tmp, payload.as_bytes()).is_ok() {
        let _ = fs::rename(&tmp, STATE_FILE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_ui_active_requires_fresh_heartbeat() {
        let dir = std::env::temp_dir().join(format!("baize-face-hb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("phone_ui");

        assert!(!phone_ui_active_at(&marker, std::time::Duration::from_secs(30)));

        fs::write(&marker, "1\n").unwrap();
        assert!(phone_ui_active_at(&marker, std::time::Duration::from_secs(30)));

        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(!phone_ui_active_at(&marker, std::time::Duration::from_millis(5)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dictated_and_vol_hud_write_atomically() {
        let dir = std::env::temp_dir().join(format!("baize-face-dictate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let dst = dir.join("dictated");

        write_atomic_json(&dst, serde_json::json!({"seq": 1, "text": "帮我写一个数独"}));
        let v: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&dst).unwrap()).unwrap();
        assert_eq!(v["text"], "帮我写一个数独");
        assert!(v.get("error").is_none());

        let vol_dst = dir.join("vol_hud");
        write_atomic_json(&vol_dst, serde_json::json!({"seq": 2, "vol": 62}));
        let v2: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&vol_dst).unwrap()).unwrap();
        assert_eq!(v2["vol"], 62);

        let _ = fs::remove_dir_all(&dir);
    }
}
