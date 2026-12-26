//! 屏显对话面（M42a）：aginx-voice 是 /run/aginx-voice/face 的唯一写者，原子换名写；
//! aterm 轮询 mtime 读（同 /run/aginx-term.inject 的先例）。触摸屏=纯显示器，
//! 脸不归 aginx-voice 画、也不归 aginx-voice 点——没有可点的东西。
//!
//! M42g 眼取景：音量+ 按下 → eye=true 且逐帧换写 eye.jpg（同目录同原子法），
//! term 主区从对话行切为渲染这张帧（成果区第一实例）——取景画面本身就是
//! 「眼睛睁开了」，人看着画面瞄准，识别成功自动进对话。

use serde::Serialize;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const FACE_DIR: &str = "/run/aginx-voice";
pub const FACE_FILE: &str = "/run/aginx-voice/face";
/// term 按住说话圆：文件在 = 按下，消失 = 松开。与音量下 PTT 并列。
pub const HOLD_FILE: &str = "/run/aginx-voice/hold";
/// 键盘听写请求：文件在 = 键盘麦克风录音中，消失 = 结束并仅返回纯文本（不触发 Agent 对话）。
pub const DICTATE_FILE: &str = "/run/aginx-voice/dictate";
/// 键盘听写结果（原子 JSON `{"seq":..,"text":"..."}` 或 `{"seq":..,"error":"..."}`），由 aginx-term 消费后删除。
pub const DICTATED_FILE: &str = "/run/aginx-voice/dictated";
/// Phone Shell 在场标记：aginx-term Phone Shell 启动后写入，voice 见此标记
/// 把自由语音转交 Phone Shell（流式调 aginx-agent + 热重载 + TTS 回播）。
pub const PHONE_UI_FILE: &str = "/run/aginx-voice/phone_ui";
/// ASR 转写交接文件（原子换名写，Phone Shell 消费后删除）。
pub const HEARD_FILE: &str = "/run/aginx-voice/heard";
/// Phone Shell 回播请求（原子换名写，voice 消费后走本地 TTS 播报）。
pub const SPEAK_FILE: &str = "/run/aginx-voice/speak";
/// 语音唤醒与聆听实时状态（原子 JSON，供 Phone Shell 渲染免手触唤醒栏）。
pub const STATE_FILE: &str = "/run/aginx-voice/state";
/// 眼取景当前帧（M42g）。voice 原子换名写，term 轮询 mtime 重渲染。
pub const EYE_JPG: &str = "/run/aginx-voice/eye.jpg";
/// term 轻触关闭镜头请求：文件出现 = 用户点击取景画面主动关闭，voice 消费后删除并停相机。
pub const EYE_CLOSE_FILE: &str = "/run/aginx-voice/eye_close";
/// AF 握手（cam-shot --af-state 落笔）：scan=扫描中 / focus=终码落 /
/// fail=扫描中止 / none=未武装。voice 据此门控取景 OCR。
pub const AF_STATE: &str = "/run/aginx-voice/af.state";

// 开机剧情 v4：line = 打字文本（ASR transcript v4③ / 文本降级回复，term
// 本地 ~90ms/char 打字机，换串即换行）。
static BOOT_LINE: Mutex<Option<String>> = Mutex::new(None);

/// 回合完成旗站立中（结果已交浏览器或降级文本——真人实测雷：结果
/// 出来后 tick 超时/纯 say 再入 run_outs 的例行刷脸会把站立行踩掉）。
/// 唯一置位点 write_doc(result=true)，任何 result=false 落盘即清。
static RESULT_STANDING: Mutex<bool> = Mutex::new(false);

/// 本回合已收尾待翻旗（刀D：Chat 臂不早翻——本回合后续 face::write 会
/// 清掉早翻的旗，统一挪到 run_outs 尾部 flush_pending）。
static PENDING: Mutex<bool> = Mutex::new(false);

/// 换打字文本。前缀延长由 term 识别并续打，其余换串从头打。
pub fn set_line(line: Option<&str>) {
    *BOOT_LINE.lock().unwrap() = line.map(str::to_string);
}

/// 打字文本当前值（#282 开机等网行所有权判据）：写入方读回自己是否还
/// 在台上——用户一说话 transcript 就顶掉等待行，watch 即知让位。
pub fn current_line() -> Option<String> {
    BOOT_LINE.lock().unwrap().clone()
}

#[derive(Serialize)]
pub struct FaceDoc {
    /// 眼取景中：Mode::Eye 整屏取景
    pub eye: bool,
    /// 回合已完成（刀D）：结果已交浏览器（show.html 接管屏幕）或降级为
    /// 文本。term 据此停「在想」动画、持帧不超时；新用户动作（PTT down/
    /// 闭眼）face::write 即清。
    pub result: bool,
    /// 打字文本（transcript/文本回复，'\n' 强制换行）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
}

/// V3（09-10）：`state` 字段退役——命令优先重写后它恒 "idle"（唯一例外
/// powerwait 也不上脸），term 的 FaceDoc 从来只读 eye/result/line（serde
/// default，多余字段透明忽略）。
fn write_doc(eye: bool, result: bool) {
    *RESULT_STANDING.lock().unwrap() = result;
    let _ = fs::create_dir_all(FACE_DIR);
    let doc = FaceDoc {
        eye,
        result,
        line: BOOT_LINE.lock().unwrap().clone(),
    };
    let tmp = format!("{FACE_FILE}.tmp");
    if let Ok(json) = serde_json::to_vec(&doc) {
        if fs::write(&tmp, &json).is_ok() {
            let _ = fs::rename(&tmp, FACE_FILE);
        }
    }
}

pub fn write(eye: bool) {
    write_doc(eye, false);
}

/// 回合完成旗（刀D）：Chat 臂收尾 stage_result 暂存，run_outs 尾部
/// flush_pending 统一翻——result=true 让 term 停动画、持帧。
pub fn write_result() {
    write_doc(false, true);
}

/// Chat 臂收尾：暂存待翻旗。不早翻——本回合后续 face::write 会清掉。
pub fn stage_result() {
    *PENDING.lock().unwrap() = true;
}

/// run_outs 尾部（followups 循环后）调用：全程序唯一翻旗点。无暂存=空转。
pub fn flush_pending() {
    let mut p = PENDING.lock().unwrap();
    if *p {
        *p = false;
        write_result();
    }
}

/// 回合完成旗站立中：run_outs 尾部例行刷脸的门。
pub fn result_standing() -> bool {
    *RESULT_STANDING.lock().unwrap()
}

/// aginx-term/调试读面
pub fn read() -> Option<String> {
    fs::read_to_string(Path::new(FACE_FILE)).ok()
}

/// Phone Shell 活跃判据：不仅要求 `/run/aginx-voice/phone_ui` 存在，还要求
/// mtime 在 30 秒内刷新过（aginx-term 每 10 秒心跳写一次）。防止 aginx-term
/// 意外重启或失屏时，voice 把识别句投进无人消费的 `/run/aginx-voice/heard`。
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
    mtime
        .elapsed()
        .map(|age| age <= max_age)
        .unwrap_or(true)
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

fn write_heard_doc(val: serde_json::Value) {
    let _ = fs::create_dir_all(FACE_DIR);
    let tmp = format!("{HEARD_FILE}.tmp");
    if let Ok(bytes) = serde_json::to_vec(&val) {
        if fs::write(&tmp, &bytes).is_ok() {
            let _ = fs::rename(&tmp, HEARD_FILE);
        }
    }
}

/// 原子发布 ASR 识别句给 Phone Shell。
pub fn write_heard_text(text: &str) {
    write_heard_doc(serde_json::json!({
        "seq": next_seq(),
        "text": text,
    }));
}

/// 原子发布 ASR 未识别/静音反馈给 Phone Shell，防止屏幕久悬「识别语音中…」。
pub fn write_heard_error(msg: &str) {
    write_heard_doc(serde_json::json!({
        "seq": next_seq(),
        "error": msg,
    }));
}

fn write_dictated_doc_to(path: &Path, val: serde_json::Value) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    if let Ok(bytes) = serde_json::to_vec(&val) {
        if fs::write(&tmp, &bytes).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}

/// 原子发布键盘纯听写文本（直接注入焦点输入框或终端，不触发白泽对话）。
pub fn write_dictated_text(text: &str) {
    write_dictated_doc_to(
        Path::new(DICTATED_FILE),
        serde_json::json!({
            "seq": next_seq(),
            "text": text,
        }),
    );
}

/// 原子发布键盘听写失败提示（防止键盘麦克风按钮一直停在「识别中…」）。
pub fn write_dictated_error(msg: &str) {
    write_dictated_doc_to(
        Path::new(DICTATED_FILE),
        serde_json::json!({
            "seq": next_seq(),
            "error": msg,
        }),
    );
}

pub fn clear_dictated() {
    let _ = fs::remove_file(DICTATED_FILE);
}

/// 原子取出 Phone Shell 写入的播报文本（读完即删，避免重复念）。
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

/// 原子发布当前语音模式/状态/唤醒词给 Phone Shell（仅在内容变化时落盘）。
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

        // Missing marker -> false
        assert!(!phone_ui_active_at(&marker, std::time::Duration::from_secs(30)));

        // Fresh marker -> true
        fs::write(&marker, "1\n").unwrap();
        assert!(phone_ui_active_at(&marker, std::time::Duration::from_secs(30)));

        // Expired budget -> false (simulates stale marker after term exit/restart)
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(!phone_ui_active_at(&marker, std::time::Duration::from_millis(5)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dictated_doc_writes_text_and_error_atomically() {
        let dir = std::env::temp_dir().join(format!("baize-face-dictate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let dst = dir.join("dictated");

        write_dictated_doc_to(&dst, serde_json::json!({"seq": 1, "text": "帮我写一个数独"}));
        let v: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&dst).unwrap()).unwrap();
        assert_eq!(v["text"], "帮我写一个数独");
        assert!(v.get("error").is_none());

        write_dictated_doc_to(&dst, serde_json::json!({"seq": 2, "error": "没听清"}));
        let v2: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&dst).unwrap()).unwrap();
        assert_eq!(v2["error"], "没听清");
        assert!(v2.get("text").is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
