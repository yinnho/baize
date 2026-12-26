//! `baize` → `diting` UI Compositor Host (`docs/DITING-UI-CONTRACT.md`).
//!
//! `aginx-term` permanently retains DRM Master, `/dev/input/*`, the System Top Bar
//! (`← 返回` / title / clock / net dot), and Safe Shell fallback. When `diting` serves
//! `/run/diting-ui.sock`, this module opens sandboxed HTML+CSS+JS surfaces (either a
//! full custom `/home/ui/home/index.html` or an on-demand mini-app under
//! `/home/ui/apps/<id>/index.html` such as Sudoku), receives XRGB8888 shared-memory
//! frames, composites them zero-copy below the System Top Bar, and routes content-relative
//! touch events (`down` / `move` / `up`) back over NDJSON UDS.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::phone_ui::{
    fill_circle_aa, fill_glass_rect, ui_measure, ui_text, ui_text_centered, PhoneUiConfig, Rect,
};
use crate::fill_rect;

pub const DEFAULT_DITING_UI_SOCKET: &str = "/run/diting-ui.sock";

pub fn resolve_diting_socket() -> PathBuf {
    if let Ok(v) = std::env::var("DITING_UI_SOCKET") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    PathBuf::from(DEFAULT_DITING_UI_SOCKET)
}

/// System top bar height owned exclusively by `aginx-term` while compositing a `diting` surface.
pub fn top_bar_height(screen_h: usize) -> usize {
    (screen_h * 38 / 1000).clamp(64, 92)
}

#[derive(Debug, Default)]
struct SurfaceShared {
    active: bool,
    session: String,
    title: String,
    shm_path: Option<PathBuf>,
    width: usize,
    height: usize,
    stride: usize,
    pixels: Vec<u32>,
    dirty: bool,
    toast: Option<(String, Instant)>,
    last_error: Option<String>,
}

/// Non-blocking UDS + XRGB8888 shm compositor client embedded in `aginx-term`.
pub struct DitingHost {
    socket_path: PathBuf,
    writer: Option<UnixStream>,
    shared: Arc<Mutex<SurfaceShared>>,
    back_rect: Rect,
    touch_in_content: bool,
    home_html_dismissed: bool,
    last_home_probe: Instant,
    last_theme_accent: String,
    last_theme_mode: String,
}

impl DitingHost {
    pub fn new(socket_path: PathBuf) -> Self {
        Self {
            socket_path,
            writer: None,
            shared: Arc::new(Mutex::new(SurfaceShared::default())),
            back_rect: Rect { x: 24, y: 12, w: 132, h: 56 },
            touch_in_content: false,
            home_html_dismissed: false,
            last_home_probe: Instant::now() - Duration::from_secs(10),
            last_theme_accent: String::new(),
            last_theme_mode: String::new(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.shared.lock().map(|s| s.active).unwrap_or(false)
    }

    pub fn last_error(&self) -> Option<String> {
        self.shared.lock().ok().and_then(|s| s.last_error.clone())
    }

    /// Check if background reader delivered a new frame or closed/errored; also auto-attach
    /// `/home/ui/home/index.html` when `diting` UI socket is live and user has not returned to Safe Shell.
    pub fn poll(
        &mut self,
        home_dir: &Path,
        screen_w: usize,
        screen_h: usize,
        cfg: &PhoneUiConfig,
    ) -> bool {
        let mut changed = false;
        let mut active_now = false;
        if let Ok(mut st) = self.shared.lock() {
            if st.dirty {
                st.dirty = false;
                changed = true;
            }
            if let Some((_, exp)) = &st.toast {
                if Instant::now() >= *exp {
                    st.toast = None;
                    changed = true;
                }
            }
            active_now = st.active;
        }

        // Propagate live theme hot-reloads to active `diting` surface per contract §1.2
        if active_now
            && (cfg.theme.accent != self.last_theme_accent || cfg.theme.mode != self.last_theme_mode)
        {
            self.send_theme_update(cfg);
        }

        // Auto-attach custom `/home/ui/home/index.html` when diting-ui socket is live
        if !active_now
            && !self.home_html_dismissed
            && self.last_home_probe.elapsed() >= Duration::from_secs(3)
        {
            self.last_home_probe = Instant::now();
            let home_entry = home_dir.join("ui/home/index.html");
            if home_entry.is_file() && self.socket_path.exists() {
                let app_root = home_dir.join("ui/home");
                let state_path = app_root.join("state.json");
                if self
                    .open_surface(
                        "home",
                        &cfg.theme.title,
                        &home_entry,
                        &app_root,
                        &state_path,
                        screen_w,
                        screen_h,
                        cfg,
                    )
                    .is_ok()
                {
                    changed = true;
                }
            }
        }

        if !active_now && self.writer.is_some() {
            self.writer = None;
        }
        changed
    }

    /// Launch an on-demand sandboxed mini-app from `/home/ui/apps/<app_id>/index.html`.
    pub fn open_app(
        &mut self,
        app_id: &str,
        title: &str,
        home_dir: &Path,
        screen_w: usize,
        screen_h: usize,
        cfg: &PhoneUiConfig,
    ) -> Result<(), String> {
        if app_id.is_empty() || app_id.contains("..") || app_id.contains('/') {
            return Err("invalid app id".into());
        }
        let app_root = home_dir.join("ui/apps").join(app_id);
        let entry = app_root.join("index.html");
        if !entry.is_file() {
            return Err(format!("未找到微应用入口: {}", entry.display()));
        }
        let state_path = app_root.join("state.json");
        self.home_html_dismissed = false;
        self.open_surface(
            &format!("app-{app_id}"),
            title,
            &entry,
            &app_root,
            &state_path,
            screen_w,
            screen_h,
            cfg,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_surface(
        &mut self,
        session: &str,
        title: &str,
        entry: &Path,
        app_root: &Path,
        state_path: &Path,
        screen_w: usize,
        screen_h: usize,
        cfg: &PhoneUiConfig,
    ) -> Result<(), String> {
        self.close();
        let stream = UnixStream::connect(&self.socket_path).map_err(|e| {
            format!(
                "diting UI 引擎未就绪 ({}): {e}",
                self.socket_path.display()
            )
        })?;
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let read_stream = stream.try_clone().map_err(|e| e.to_string())?;

        let content_h = screen_h.saturating_sub(top_bar_height(screen_h)).max(100);
        if let Ok(mut st) = self.shared.lock() {
            st.active = true;
            st.session = session.to_string();
            st.title = title.to_string();
            st.shm_path = None;
            st.width = screen_w;
            st.height = content_h;
            st.stride = screen_w * 4;
            st.pixels.clear();
            st.dirty = true;
            st.last_error = None;
        }
        self.writer = Some(stream);
        self.last_theme_accent = cfg.theme.accent.clone();
        self.last_theme_mode = cfg.theme.mode.clone();

        let open_cmd = json!({
            "op": "open",
            "session": session,
            "entry": entry.to_string_lossy(),
            "width": screen_w,
            "height": content_h,
            "sandbox": true,
            "app_root": app_root.to_string_lossy(),
            "state_path": state_path.to_string_lossy(),
            "theme": theme_payload(cfg),
        });
        if let Err(e) = self.send_json(&open_cmd) {
            if let Ok(mut st) = self.shared.lock() {
                st.active = false;
                st.last_error = Some(e.clone());
            }
            self.writer = None;
            return Err(e);
        }

        let shared = Arc::clone(&self.shared);
        let sess_owned = session.to_string();
        std::thread::spawn(move || {
            reader_loop(read_stream, shared, sess_owned);
        });
        Ok(())
    }

    /// Forward touch event; returns `true` if handled (either `← 返回` button or forwarded to `diting`).
    pub fn handle_touch(
        &mut self,
        phase: &str,
        x: usize,
        y: usize,
        screen_h: usize,
    ) -> bool {
        if !self.is_active() {
            self.touch_in_content = false;
            return false;
        }
        let bar_h = top_bar_height(screen_h);
        match phase {
            "down" => {
                if y < bar_h {
                    self.touch_in_content = false;
                    let pad = 18usize;
                    let hit_back = x >= self.back_rect.x.saturating_sub(pad)
                        && x <= self.back_rect.x + self.back_rect.w + pad
                        && y >= self.back_rect.y.saturating_sub(pad)
                        && y <= self.back_rect.y + self.back_rect.h + pad;
                    if hit_back {
                        self.home_html_dismissed = true;
                        self.close();
                    }
                    return true;
                }
                self.touch_in_content = true;
            }
            "move" => {
                if !self.touch_in_content {
                    return true;
                }
            }
            "up" | "cancel" => {
                if !self.touch_in_content {
                    // Ignore orphan lift from the launcher tap that just opened this surface.
                    return true;
                }
                self.touch_in_content = false;
            }
            _ => {}
        }
        let session = self
            .shared
            .lock()
            .map(|s| s.session.clone())
            .unwrap_or_default();
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let cmd = json!({
            "op": "touch",
            "session": session,
            "phase": phase,
            "x": x,
            "y": y.saturating_sub(bar_h),
            "ts_ms": ts_ms,
        });
        if self.send_json(&cmd).is_err() {
            self.close();
        }
        true
    }

    pub fn send_theme_update(&mut self, cfg: &PhoneUiConfig) {
        if !self.is_active() {
            return;
        }
        let session = self
            .shared
            .lock()
            .map(|s| s.session.clone())
            .unwrap_or_default();
        let cmd = json!({
            "op": "theme_update",
            "session": session,
            "theme": theme_payload(cfg),
        });
        self.last_theme_accent = cfg.theme.accent.clone();
        self.last_theme_mode = cfg.theme.mode.clone();
        let _ = self.send_json(&cmd);
    }

    pub fn send_reload(&mut self) {
        if !self.is_active() {
            return;
        }
        let session = self
            .shared
            .lock()
            .map(|s| s.session.clone())
            .unwrap_or_default();
        let _ = self.send_json(&json!({ "op": "reload", "session": session }));
    }

    pub fn close(&mut self) {
        self.touch_in_content = false;
        let session = self
            .shared
            .lock()
            .map(|mut s| {
                s.active = false;
                s.dirty = true;
                s.session.clone()
            })
            .unwrap_or_default();
        if self.writer.is_some() && !session.is_empty() {
            let _ = self.send_json(&json!({ "op": "close", "session": session }));
        }
        self.writer = None;
    }

    fn send_json(&mut self, val: &Value) -> Result<(), String> {
        let Some(ref mut w) = self.writer else {
            return Err("diting socket not connected".into());
        };
        let mut line = serde_json::to_string(val).map_err(|e| e.to_string())?;
        line.push('\n');
        w.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
        w.flush().map_err(|e| e.to_string())
    }

    /// Composite System Top Bar + `diting` XRGB8888 surface onto the DRM framebuffer.
    #[allow(clippy::too_many_arguments)]
    pub fn composite(
        &mut self,
        pix: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
        cfg: &PhoneUiConfig,
        time: &str,
        net: bool,
    ) {
        let pal = cfg.palette();
        let bar_h = top_bar_height(h);
        let sf = (w as f32 / 1080.0).clamp(0.62, 1.25);

        // 1. System Top Bar (permanently owned by aginx-term)
        fill_rect(pix, pitch, w, h, 0, 0, w as i32, bar_h as i32, pal.bg);
        fill_rect(pix, pitch, w, h, 0, bar_h.saturating_sub(1) as i32, w as i32, 1, pal.border_lo);

        let back_w = (128.0 * sf).round() as usize;
        let back_h = (48.0 * sf).round() as usize;
        let back_rect = Rect {
            x: (28.0 * sf) as usize,
            y: bar_h.saturating_sub(back_h) / 2,
            w: back_w,
            h: back_h,
        };
        self.back_rect = back_rect;
        fill_glass_rect(
            pix, pitch, w, h, back_rect, back_h / 2,
            pal.pill_top, pal.pill_bot, pal.border_hi, pal.border_lo, 235, Some(pal.accent),
        );
        ui_text_centered(
            pix, pitch, w, h, font,
            (back_rect.x + back_rect.w / 2) as i32,
            (back_rect.y as f32 + (back_h as f32 - 22.0 * sf) * 0.44) as i32,
            "< 返回", 22.0 * sf, 0, true, pal.ink,
        );

        let (title, toast) = self
            .shared
            .lock()
            .map(|s| (s.title.clone(), s.toast.as_ref().map(|(m, _)| m.clone())))
            .unwrap_or_default();
        ui_text_centered(
            pix, pitch, w, h, font, w as i32 / 2,
            ((bar_h as f32 - 26.0 * sf) * 0.44) as i32,
            &title, 26.0 * sf, 0, true, pal.ink,
        );

        // Right clock + net dot
        let tw = ui_measure(time, 24.0 * sf, 0) as usize;
        let right_pad = (28.0 * sf) as usize;
        fill_circle_aa(
            pix, pitch, w, h,
            (w.saturating_sub(right_pad + 8)) as f32,
            (bar_h / 2) as f32,
            5.5 * sf,
            if net { pal.accent } else { pal.warn },
            255,
        );
        ui_text(
            pix, pitch, w, h, font,
            w.saturating_sub(right_pad + 26 + tw) as i32,
            ((bar_h as f32 - 24.0 * sf) * 0.46) as i32,
            time, 24.0 * sf, 0, true, pal.ink_sub,
        );

        // 2. Blit `diting` XRGB8888 surface directly into rows `[bar_h .. h]` (zero conversion!)
        if let Ok(st) = self.shared.lock() {
            if st.pixels.is_empty() || st.width == 0 || st.height == 0 {
                fill_rect(
                    pix, pitch, w, h, 0, bar_h as i32, w as i32, h.saturating_sub(bar_h) as i32,
                    pal.bg,
                );
                ui_text_centered(
                    pix, pitch, w, h, font, w as i32 / 2, (h / 2) as i32,
                    "正在加载 diting 画面…", 26.0 * sf, 0, false, pal.dim,
                );
            } else {
                let copy_h = st.height.min(h.saturating_sub(bar_h));
                let copy_w = st.width.min(w);
                for row in 0..copy_h {
                    let src_off = row * st.width;
                    let dst_off = (bar_h + row) * pitch;
                    if src_off + copy_w <= st.pixels.len() && dst_off + copy_w <= pix.len() {
                        pix[dst_off..dst_off + copy_w]
                            .copy_from_slice(&st.pixels[src_off..src_off + copy_w]);
                    }
                }
            }
        }

        // 3. Optional floating toast overlay
        if let Some(msg) = toast {
            let tw = ui_measure(&msg, 22.0 * sf, 0) as usize;
            let pw = (tw + (48.0 * sf) as usize).min(w.saturating_sub(48));
            let ph = (52.0 * sf).round() as usize;
            let prect = Rect {
                x: (w.saturating_sub(pw)) / 2,
                y: h.saturating_sub(ph + (52.0 * sf) as usize),
                w: pw,
                h: ph,
            };
            fill_glass_rect(
                pix, pitch, w, h, prect, ph / 2,
                pal.pill_top, pal.pill_bot, pal.accent, pal.border_lo, 240, Some(pal.accent),
            );
            ui_text_centered(
                pix, pitch, w, h, font, w as i32 / 2,
                (prect.y as f32 + (ph as f32 - 22.0 * sf) * 0.44) as i32,
                &msg, 22.0 * sf, 0, false, pal.ink,
            );
        }
    }
}

fn theme_payload(cfg: &PhoneUiConfig) -> Value {
    let p = cfg.palette();
    let hex = |c: u32| format!("#{:06x}", c & 0x00FF_FFFF);
    json!({
        "mode": cfg.theme.mode,
        "bg": hex(p.bg),
        "card": hex(p.card_top),
        "ink": hex(p.ink),
        "dim": hex(p.dim),
        "accent": hex(p.accent),
    })
}

fn reader_loop(stream: UnixStream, shared: Arc<Mutex<SurfaceShared>>, session: String) {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => {
                if let Ok(mut st) = shared.lock() {
                    if st.session == session && st.active {
                        st.active = false;
                        st.last_error = Some("diting 连接断开，已退回安全壳".into());
                        st.dirty = true;
                    }
                }
                break;
            }
            Ok(_) => {}
        }
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if v.get("session").and_then(|s| s.as_str()).unwrap_or(&session) != session {
            continue;
        }
        match v.get("event").and_then(|e| e.as_str()).unwrap_or("") {
            "opened" => {
                let fmt = v.get("format").and_then(|f| f.as_str()).unwrap_or("xrgb8888");
                let shm = v.get("shm_path").and_then(|s| s.as_str()).map(PathBuf::from);
                let rw = v.get("width").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
                let rh = v.get("height").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
                let stride = v.get("stride").and_then(|n| n.as_u64()).unwrap_or((rw * 4) as u64) as usize;
                if fmt != "xrgb8888" || shm.is_none() || rw == 0 || rh == 0 {
                    if let Ok(mut st) = shared.lock() {
                        st.active = false;
                        st.last_error = Some("diting opened 参数无效，已退回安全壳".into());
                        st.dirty = true;
                    }
                    break;
                }
                if let Ok(mut st) = shared.lock() {
                    st.shm_path = shm;
                    st.width = rw;
                    st.height = rh;
                    st.stride = stride;
                    st.pixels = vec![0u32; rw * rh];
                    st.dirty = true;
                }
            }
            "frame_ready" => {
                let dirty_rect = v.get("dirty").and_then(|d| {
                    Some((
                        d.get("x")?.as_u64()? as usize,
                        d.get("y")?.as_u64()? as usize,
                        d.get("w")?.as_u64()? as usize,
                        d.get("h")?.as_u64()? as usize,
                    ))
                });
                let snapshot = shared
                    .lock()
                    .ok()
                    .and_then(|s| Some((s.shm_path.clone()?, s.width, s.height, s.stride)));
                if let Some((shm_path, rw, rh, stride)) = snapshot {
                    if let Ok(mut st) = shared.lock() {
                        if read_shm_into(&shm_path, rw, rh, stride, dirty_rect, &mut st.pixels).is_ok() {
                            st.dirty = true;
                        }
                    }
                }
            }
            "toast" => {
                if let Some(msg) = v.get("message").and_then(|m| m.as_str()) {
                    if let Ok(mut st) = shared.lock() {
                        st.toast = Some((msg.to_string(), Instant::now() + Duration::from_millis(2800)));
                        st.dirty = true;
                    }
                }
            }
            "close_request" => {
                if let Ok(mut st) = shared.lock() {
                    st.active = false;
                    st.dirty = true;
                }
                break;
            }
            "error" => {
                let code = v.get("code").and_then(|c| c.as_str()).unwrap_or("error");
                let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("diting error");
                if let Ok(mut st) = shared.lock() {
                    st.active = false;
                    st.last_error = Some(format!("diting 异常 ({code}): {msg}，已切回安全壳"));
                    st.dirty = true;
                }
                break;
            }
            _ => {}
        }
    }
}

fn read_shm_into(
    path: &Path,
    width: usize,
    height: usize,
    stride: usize,
    dirty: Option<(usize, usize, usize, usize)>,
    dst: &mut [u32],
) -> std::io::Result<()> {
    let mut f = File::open(path)?;
    let (dx, dy, dw, dh) = dirty.unwrap_or((0, 0, width, height));
    let x0 = dx.min(width);
    let y0 = dy.min(height);
    let x1 = (dx + dw).min(width);
    let y1 = (dy + dh).min(height);
    if x0 >= x1 || y0 >= y1 {
        return Ok(());
    }
    let row_bytes = (x1 - x0) * 4;
    let mut raw = vec![0u8; row_bytes];
    for y in y0..y1 {
        let off = (y * stride + x0 * 4) as u64;
        f.seek(SeekFrom::Start(off))?;
        f.read_exact(&mut raw)?;
        let dst_row = y * width + x0;
        for (i, chunk) in raw.chunks_exact(4).enumerate() {
            dst[dst_row + i] = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) & 0x00FF_FFFF;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::net::UnixListener;

    /// Positive: real mock `diting` UDS server + XRGB8888 shm frame -> composite below top bar,
    /// translate touch coordinates `(x, y - top_bar_h)`, send `theme_update`, and close on `< 返回`.
    #[test]
    fn diting_host_composites_xrgb_shm_routes_touch_and_closes_cleanly() {
        let dir = std::env::temp_dir().join(format!("baize-diting-host-ok-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/apps/sudoku")).unwrap();
        fs::write(dir.join("ui/apps/sudoku/index.html"), "<html><body>sudoku</body></html>").unwrap();

        let sock = dir.join("diting-ui.sock");
        let shm_file = dir.join("surface.raw");
        let listener = UnixListener::bind(&sock).unwrap();

        let (w, h) = (720usize, 1280usize);
        let bar_h = top_bar_height(h);
        let content_h = h - bar_h;
        let test_color: u32 = 0x001A_B2C3;

        let shm_srv = shm_file.clone();
        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();

            // 1. Expect `open`
            r.read_line(&mut line).unwrap();
            let open_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(open_msg["op"], "open");
            assert_eq!(open_msg["sandbox"], true);
            assert_eq!(open_msg["width"], w);
            assert_eq!(open_msg["height"], content_h);

            // Paint a real XRGB8888 shared-memory frame
            let mut raw = Vec::with_capacity(w * content_h * 4);
            let px_bytes = test_color.to_le_bytes();
            for _ in 0..(w * content_h) {
                raw.extend_from_slice(&px_bytes);
            }
            fs::write(&shm_srv, &raw).unwrap();

            writeln!(
                s,
                "{}",
                json!({
                    "event": "opened",
                    "session": open_msg["session"],
                    "shm_path": shm_srv.to_string_lossy(),
                    "width": w,
                    "height": content_h,
                    "stride": w * 4,
                    "format": "xrgb8888"
                })
            )
            .unwrap();
            writeln!(
                s,
                "{}",
                json!({
                    "event": "frame_ready",
                    "session": open_msg["session"],
                    "seq": 1,
                    "dirty": { "x": 0, "y": 0, "w": w, "h": content_h },
                    "render_ms": 6
                })
            )
            .unwrap();
            s.flush().unwrap();

            // 2. Expect content-relative `touch` down AND up (orphan up before down must be suppressed!)
            line.clear();
            r.read_line(&mut line).unwrap();
            let touch_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(touch_msg["op"], "touch");
            assert_eq!(touch_msg["phase"], "down");
            assert_eq!(touch_msg["x"], 360);
            assert_eq!(touch_msg["y"], 400 - bar_h);

            line.clear();
            r.read_line(&mut line).unwrap();
            let up_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(up_msg["op"], "touch");
            assert_eq!(up_msg["phase"], "up");
            assert_eq!(up_msg["x"], 360);
            assert_eq!(up_msg["y"], 400 - bar_h);

            // 3. Expect `close` when `< 返回` is tapped
            line.clear();
            r.read_line(&mut line).unwrap();
            let close_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(close_msg["op"], "close");
        });

        let cfg = PhoneUiConfig::load(&dir);
        let mut host = DitingHost::new(sock.clone());
        host.open_app("sudoku", "数独", &dir, w, h, &cfg).unwrap();
        assert!(host.is_active());

        // Wait for background reader to ingest `frame_ready`
        for _ in 0..80 {
            if host.poll(&dir, w, h, &cfg) {
                let ready = host.shared.lock().map(|s| !s.pixels.is_empty()).unwrap_or(false);
                if ready {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        // Composite onto framebuffer and assert top bar preserved + surface pixels exact
        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        host.composite(&mut pix, w, w, h, &font, &cfg, "10:35", true);
        assert_eq!(pix[(bar_h + 20) * w + 100], test_color);
        assert_ne!(pix[10 * w + 10], test_color);

        // Negative: orphan `up` right after opening (from launcher button release) must NOT forward
        assert!(host.handle_touch("up", 360, 400, h));
        // Positive: real tap (`down` + `up`) in content area -> both forwarded with y - bar_h
        assert!(host.handle_touch("down", 360, 400, h));
        assert!(host.handle_touch("up", 360, 400, h));
        // Touch on `< 返回` pill -> immediately closes & returns to Safe Shell
        assert!(host.handle_touch("down", host.back_rect.x + 10, host.back_rect.y + 10, h));
        assert!(!host.is_active());

        srv.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    /// Negative: JS timeout error from `diting` must immediately fall back to Safe Shell.
    #[test]
    fn diting_host_js_timeout_falls_back_to_safe_shell() {
        let dir = std::env::temp_dir().join(format!("baize-diting-host-err-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/apps/bad")).unwrap();
        fs::write(dir.join("ui/apps/bad/index.html"), "<script>while(1){}</script>").unwrap();

        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let open_msg: Value = serde_json::from_str(&line).unwrap();
            writeln!(
                s,
                "{}",
                json!({
                    "event": "error",
                    "session": open_msg["session"],
                    "code": "js_timeout",
                    "message": "onclick exceeded 50ms limit"
                })
            )
            .unwrap();
            s.flush().unwrap();
        });

        let cfg = PhoneUiConfig::load(&dir);
        let mut host = DitingHost::new(sock.clone());
        host.open_app("bad", "异常页", &dir, 720, 1280, &cfg).unwrap();

        for _ in 0..80 {
            host.poll(&dir, 720, 1280, &cfg);
            if !host.is_active() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        srv.join().unwrap();
        assert!(!host.is_active());
        assert!(host.last_error().unwrap_or_default().contains("js_timeout"));

        let _ = fs::remove_dir_all(&dir);
    }
}
