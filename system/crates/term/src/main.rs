//! `aginx-term` — L3 Phone Shell DRM host for `baize`.
//!
//! Three explicit modes (zero legacy Gen-2 `Home`/`Cam`/`Photos`/`Settings`/`Install` bloat):
//! - `Mode::Desktop`: Fullscreen `diting` Web Desktop (`/home/ui/home/index.html` + sandboxed
//!   mini-apps + Unified System Keyboard on `<input>` focus) with `phone_ui` Safe Shell fallback.
//! - `Mode::TuiApp(TuiSession)`: Native ARM64-musl CLI/TUI apps (`Claude Code`, `Grok`, `Codex`,
//!   `终端`) with punch-hole-safe top bar (`< 返回` | title | `收起键盘`/`弹出键盘`), Unified
//!   System Keyboard + Pinyin IME, and auto-SOCKS5 proxy (`127.0.0.1:8800`).
//! - `Mode::Eye`: Fullscreen camera viewfinder for `aginx-voice` eye mode and Web Desktop
//!   `"扫码安装"` (`BAIZEAPP1:` / `baize://install` / `AGINXPAIR1` / `WIFI:`).
//!
//! Host visual verification:
//! - `aginx-term --ppm <out>` (renders terminal + IME + Phone Shell faces without DRM)
//! - `aginx-term --ppm-phone <out>` / `--ppm-phone-preset <zen|chat|cyber> <out>`

mod apps_host;
mod camera_host;
mod chrome;
mod cjk;
mod diting_host;
mod diting_ipc;
mod diting_rpc;
mod drm;
mod eye;
mod font;
mod gfx;
mod ppm_tool;
mod tui_render;
mod ime_icons;
mod ime_ui;
mod input;
mod jianmu_channels;
mod jianmu_host;
mod jianmu_send;
mod kb;
mod launch;
mod dy_host;
mod gzh_host;
mod mail_host;
mod media_audio;
mod media_host;
mod media_player;
mod phone_ui;
mod pinyin;
mod pty;
mod recorder;
mod research_host;
mod safe_shell;
mod term;
mod ui_config;

use drm::Drm;
use eye::{
    ino_drain, ino_init, ino_rearm, pick_pair_payload, set_eye_affinity, spawn_pair_apply,
    term_eye_respawn, term_eye_spawn, term_eye_stop, PairJob, TermEye, TermEyeExit, VoiceView,
    PAIR_JOB_BUDGET, TEYE_QR_EVERY, TEYE_RETRIES, TEYE_STUCK_SECS, TEYE_VIEW_SECS, VOICE_EYE,
    VOICE_EYE_CLOSE,
};
use gfx::{draw_centered, fill_rect};
use ppm_tool::{host_ppm, host_ppm_phone, ppm_dump};
use tui_render::{term_cell_geom, Render};
use ime_ui::{DictationController, KbInputState, KbTouchAction, KeyboardMode};
use input::InputEvent;
use kb::{Kb, KeyReader, Touch, TouchReader, KEY_POWER};
use pty::{
    child_exited, dispatch_diting_ime_event, inject_child, spawn_shell, spawn_shell_in,
    terminate_child_async, tui_toolbar_height, tui_toolbar_hit, TuiToolbarBtn,
};
use recorder::ScreenRecorder;
use std::io::Write as _;
use std::os::unix::io::AsRawFd;
use std::time::{Duration, Instant};
use term::Term;

pub(crate) const BG: u32 = 0x0000_0000;
pub(crate) const GREEN: u32 = 0x0034_D399;
pub(crate) const WHITE: u32 = 0x00F5_F7FA;
pub(crate) const ROW_GAP: usize = 8;

// Power management: short press toggles blank; hold >= 1.2s shuts down; 60s idle blanks non-Desktop modes.
const POWER_HOLD: Duration = Duration::from_millis(1200);
const IDLE_BLANK: Duration = Duration::from_secs(60);

const VOICE_HOLD: &str = "/run/aginx-voice/hold";
const BOOT_STATE_PATH: &str = "/run/boot.state";
const SLIDE_CANCEL_PX: isize = 24;

// ---------------- clock & status helpers ----------------

pub(crate) struct Clock {
    pub(crate) time: String,
    pub(crate) date: String,
}

fn clock_from_parts(hour: u32, minute: u32, month: u32, day: u32, wday: u32) -> Clock {
    const WD: [&str; 7] = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
    Clock {
        time: format!("{hour}:{minute:02}"),
        date: format!("{month}月{day}日 {}", WD[(wday as usize) % 7]),
    }
}

pub(crate) fn read_clock(tz: &str) -> Clock {
    let out = std::process::Command::new("date")
        .args(["+%H %M %m %d %w"])
        .env("TZ", tz)
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok());
    if let Some(s) = out {
        let mut it = s.split_whitespace();
        if let (Some(h), Some(mi), Some(mo), Some(d), Some(w)) =
            (it.next(), it.next(), it.next(), it.next(), it.next())
            && let (Ok(h), Ok(mi), Ok(mo), Ok(d), Ok(w)) =
                (h.parse(), mi.parse(), mo.parse(), d.parse(), w.parse())
            {
                return clock_from_parts(h, mi, mo, d, w);
            }
    }
    Clock {
        time: "--:--".into(),
        date: String::new(),
    }
}

fn boot_state_has_internet() -> bool {
    std::fs::read_to_string(BOOT_STATE_PATH)
        .map(|s| s.lines().any(|l| l.trim_start().starts_with("internet ok")))
        .unwrap_or(false)
}

fn talk_hold_set() {
    let _ = std::fs::create_dir_all("/run/aginx-voice");
    let _ = std::fs::write(VOICE_HOLD, "");
}

fn talk_hold_clear() {
    let _ = std::fs::remove_file(VOICE_HOLD);
}

// ---------------- explicit 3-mode state machine ----------------

struct TuiSession {
    child: pty::Child,
    title: String,
    return_to_home: bool,
    toolbar_touch: bool,
}

enum Mode {
    Desktop,
    TuiApp(TuiSession),
    Eye,
    VideoPlayer(Box<media_player::VideoSession>),
}

fn power_off(d: &mut Drm, font: &[[u8; 8]; 128], canvas: &mut [u32], blanked: bool) {
    let (w, h, pitch) = (d.width as usize, d.height as usize, d.pitch_px());
    fill_rect(canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
    draw_centered(canvas, pitch, w, h, font, (h as i32 - 8 * 5) / 2, "POWERING OFF", 5, GREEN);
    d.back_buf().copy_from_slice(canvas);
    if blanked {
        d.dpms(true);
    } else {
        d.present();
    }
    let _ = std::process::Command::new(launch::BIN_AGINX_REBOOT)
        .arg("poweroff")
        .spawn();
    std::process::exit(0);
}

fn release_panel_off_holder() {
    for stale in ["/run/diting/show.html", "/run/aginxbrowser/show.html"] {
        if std::path::Path::new(stale).exists() {
            let _ = std::fs::remove_file(stale);
        }
    }

    let my_pid = std::process::id();
    let mut victims: Vec<(i32, String)> = Vec::new();
    let mut diting_pids: Vec<i32> = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for entry in rd.flatten() {
            let name = entry.file_name();
            let Some(pid) = name.to_str().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            if pid == my_pid {
                continue;
            }
            let p = entry.path();
            let comm = std::fs::read_to_string(p.join("comm")).unwrap_or_default();
            let cmdline = std::fs::read(p.join("cmdline")).unwrap_or_default();
            let cmd_str = String::from_utf8_lossy(&cmdline);
            if comm.trim() == "aginx-panel-off" || cmd_str.contains("aginx-panel-off") {
                victims.push((pid as i32, "aginx-panel-off".into()));
            } else if comm.trim() == "diting" && proc_holds_drm_card(&p) {
                diting_pids.push(pid as i32);
            }
        }
    }

    if !diting_pids.is_empty() {
        for _ in 0..8 {
            if !diting_pids
                .iter()
                .any(|&pid| proc_holds_drm_card(std::path::Path::new(&format!("/proc/{pid}"))))
            {
                diting_pids.clear();
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        for pid in diting_pids {
            victims.push((pid, "diting(drm-hijack)".into()));
        }
    }

    if victims.is_empty() {
        return;
    }
    for (pid, label) in &victims {
        eprintln!("aginx-term: releasing DRM holder {label} (pid {pid})");
        unsafe {
            libc::kill(*pid, libc::SIGTERM);
        }
    }
    for _ in 0..16 {
        let still_holding = victims.iter().any(|(pid, _)| {
            let p = std::path::PathBuf::from(format!("/proc/{pid}"));
            p.exists() && proc_holds_drm_card(&p)
        });
        if !still_holding {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn proc_holds_drm_card(proc_dir: &std::path::Path) -> bool {
    let Ok(rd) = std::fs::read_dir(proc_dir.join("fd")) else {
        return false;
    };
    for entry in rd.flatten() {
        if let Ok(target) = std::fs::read_link(entry.path())
            && target.to_string_lossy().contains("/dev/dri/card") {
                return true;
            }
    }
    false
}

/// Sync PTY window size & clear the terminal body beneath the TUI top bar whenever
/// the on-screen keyboard toggles in `Mode::TuiApp`.
#[allow(clippy::too_many_arguments)]
fn apply_tui_kb_resize(
    term: &mut Term,
    child: &pty::Child,
    rows: usize,
    cols: usize,
    canvas: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    tui_bar_h: usize,
) {
    term.resize_rows(rows);
    let ws = libc::winsize {
        ws_row: rows as u16,
        ws_col: cols as u16,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    unsafe {
        libc::ioctl(child.master.as_raw_fd(), libc::TIOCSWINSZ as _, &ws);
    }
    fill_rect(
        canvas,
        pitch,
        w,
        h,
        0,
        tui_bar_h as i32,
        w as i32,
        (h - tui_bar_h) as i32,
        BG,
    );
}

/// Dismiss an active `Mode::Eye` viewfinder cleanly (term-owned QR scanner returns to
/// originating app/Desktop; voice-owned camera signals `aginx-voice` via `VOICE_EYE_CLOSE`).
#[allow(clippy::too_many_arguments)]
fn dismiss_eye_mode(
    term_eye: &mut Option<TermEye>,
    eye_for_app_install: &mut bool,
    eye_scan_return: &mut Option<(String, String)>,
    mode_before_eye: &mut Option<Box<Mode>>,
    mode: &mut Mode,
    diting: &mut diting_host::DitingHost,
    phone_shell: &phone_ui::PhoneShellRuntime,
    canvas: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    term: &mut Term,
    kb_dirty: &mut bool,
    redraw: &mut bool,
) {
    if term_eye.is_some() {
        term_eye_stop(term_eye);
        if *eye_for_app_install {
            *eye_for_app_install = false;
            if let Some((aid, atitle)) = eye_scan_return.take() {
                let _ = diting.open_app(&aid, &atitle, &phone_shell.home_dir, w, h, &phone_shell.cfg);
            } else {
                diting.resume_home();
            }
        }
        *mode = mode_before_eye.take().map(|m| *m).unwrap_or(Mode::Desktop);
        fill_rect(canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
        *kb_dirty = true;
        term.mark_all();
        *redraw = true;
    } else {
        let _ = std::fs::create_dir_all("/run/aginx-voice");
        let _ = std::fs::write(VOICE_EYE_CLOSE, "");
    }
}

// ---------------- main ----------------

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "--ppm" {
        host_ppm(args.get(2).map(String::as_str).unwrap_or("/tmp/aginx-term.ppm"));
        return;
    }
    if args.len() > 1 && (args[1] == "--ppm-phone" || args[1] == "--ppm-phone-reply") {
        let mode_arg = if args[1] == "--ppm-phone-reply" { "reply" } else { "idle" };
        host_ppm_phone(
            args.get(2)
                .map(String::as_str)
                .unwrap_or("/tmp/baize-phone-shell.ppm"),
            mode_arg,
        );
        return;
    }
    if args.len() > 2 && args[1] == "--ppm-phone-preset" {
        host_ppm_phone(
            args.get(3)
                .map(String::as_str)
                .unwrap_or("/tmp/baize-phone-preset.ppm"),
            args[2].as_str(),
        );
        return;
    }
    if args.len() > 2 && args[1] == "--bench-video" {
        let max_f = args
            .get(3)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(90);
        media_player::bench_video(std::path::Path::new(&args[2]), max_f);
        return;
    }

    if !phone_ui::should_start_phone_shell(hwd::load_or_exit()) {
        eprintln!("aginx-term: headless device (shell=terminal) — exiting cleanly");
        return;
    }

    let font = font::font_init();
    release_panel_off_holder();
    let mut d = match Drm::wait_up() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("aginx-term: {e}");
            std::process::exit(1);
        }
    };
    let (w, h) = (d.width as usize, d.height as usize);
    let pitch = d.pitch_px();
    {
        let p = hwd::load_or_exit();
        if p.panel.width != d.width || p.panel.height != d.height {
            eprintln!(
                "aginx-term: panel mismatch — drm {}x{}, profile {}x{} ({})",
                d.width, d.height, p.panel.width, p.panel.height, p.device.name
            );
        }
    }

    pinyin::prewarm();
    let mut phone_shell = phone_ui::PhoneShellRuntime::new(
        phone_ui::resolve_home_dir(),
        std::path::PathBuf::from(phone_ui::DEFAULT_AGENT_SOCKET),
    );
    let mut kb = Kb::new();
    let mut ime = pinyin::Ime::with_home(&phone_shell.home_dir);
    let mut dictation = DictationController::new();
    let kg = Kb::geom(w, h);
    let lg = launch::Geom::new(w, h);

    let mut scale = 5usize;
    let tui_bar_h = tui_toolbar_height(h);
    let area_top = tui_bar_h + 12;
    let area_bottom = |vis: bool| if vis { KeyboardMode::Tui.top_y(&kg) } else { h - 24 };
    let rows_for = |vis: bool, sc: usize| {
        let cg = term_cell_geom(w, sc);
        ((area_bottom(vis).saturating_sub(area_top)) / cg.stride).max(4)
    };
    let cols_for = |sc: usize| {
        let cg = term_cell_geom(w, sc);
        (w.saturating_sub(2 * cg.x_off) / cg.cell_w).max(20)
    };
    let mut term_cols = cols_for(scale);
    let mut kb_visible = false;
    let mut tui_scroll_accum: isize = 0;
    let mut sync_wait_since: Option<Instant> = None;

    let mut term = Term::new(term_cols, rows_for(kb_visible, scale));
    let mut parser = vte::Parser::new();

    let mut voice = VoiceView::default();
    let mut mode = {
        voice.poll();
        if voice.alive && voice.doc.eye {
            Mode::Eye
        } else {
            Mode::Desktop
        }
    };
    let tz = hwd::load_or_exit().tz.clone();
    let mut clock = read_clock(&tz);
    let mut clock_at = Instant::now();
    let mut diting = diting_host::DitingHost::new(diting_host::resolve_diting_socket());
    let mut diting_last_xy: (usize, usize) = (0, 0);
    let mut diting_kb_touch = false;
    let mut kb_state = KbInputState::new();
    let mut web_ime_was_active = false;

    let mut eye_on_prev = voice.alive && voice.doc.eye;
    let mut eye_for_app_install = false;
    let mut eye_scan_return: Option<(String, String)> = None;
    let mut term_eye: Option<TermEye> = None;
    let mut pair_job: Option<PairJob> = None;
    let mut mode_before_eye: Option<Box<Mode>> = None;
    let mut eye_parked = false;

    let mut talk_holding = false;
    let mut voice_bar_hold = false;
    let mut eye_dismiss_swallow = false;
    let mut slide_dx: isize = 0;
    let mut slide_dy: isize = 0;

    if let Ok(prog) = std::env::var("AGINX_TERM_START") {
        let prog_str = prog.trim().to_string();
        if !prog_str.is_empty() {
            scale = launch::scale_for(&prog_str);
            term_cols = cols_for(scale);
            let nr = rows_for(kb_visible, scale);
            term = Term::new(term_cols, nr);
            match spawn_shell(term_cols as u16, nr as u16, &[prog_str.as_str()]) {
                Ok(child) => {
                    mode = Mode::TuiApp(TuiSession {
                        child,
                        title: prog_str,
                        return_to_home: false,
                        toolbar_touch: false,
                    });
                }
                Err(e) => eprintln!("aginx-term: AGINX_TERM_START spawn: {e}"),
            }
        }
    }

    let ipt = hwd::load_or_exit().input.term.clone();
    let mut touch = TouchReader::open(&ipt.touch_device, w as i32, h as i32);
    let mut pwr = KeyReader::open(&ipt.power_device);
    let mut blanked = false;
    let mut last_input = Instant::now();
    let mut power_down: Option<Instant> = None;

    let mut canvas = vec![0u32; pitch * h];
    {
        let r = Render { font: &font, w, h, pitch };
        let buf = &mut canvas[..];
        match &mode {
            Mode::Desktop => {
                // Deep ocean-midnight boot backdrop matching Home wallpaper so the legacy
                // Safe Shell never flashes before `diting` attaches its first frame (~50ms later).
                fill_rect(buf, pitch, w, h, 0, 0, w as i32, h as i32, 0x000A_2138);
            }
            Mode::Eye => r.eye(buf, &voice, &lg),
            Mode::VideoPlayer(_) => {
                fill_rect(buf, pitch, w, h, 0, 0, w as i32, h as i32, 0x0000_0000);
            }
            Mode::TuiApp(sess) => {
                let cg = term_cell_geom(w, scale);
                fill_rect(buf, pitch, w, h, 0, 0, w as i32, h as i32, term.canvas_bg());
                r.tui_toolbar(buf, tui_bar_h, &sess.title, kb_visible, &phone_shell.cfg);
                r.terminal(buf, &term, area_top, scale, true, cg);
            }
        }
        if kb_visible {
            ime_ui::paint_keyboard(
                buf,
                pitch,
                w,
                h,
                &font,
                &kg,
                &kb,
                &ime,
                &dictation,
                &phone_shell.cfg,
                KeyboardMode::Tui,
            );
        }
        d.back_buf().copy_from_slice(&canvas);
        if let Err(e) = d.initial_modeset() {
            eprintln!("aginx-term: modeset: {e}");
            std::process::exit(1);
        }
    }

    let mut last_blink = Instant::now();
    let mut blink_on = false;
    let mut last_breath = Instant::now();
    let mut breath_tick: u8 = 16;
    let mut kb_dirty = true;
    let mut held: Option<(InputEvent, Instant)> = None;
    let mut down_y = 0usize;
    let (ino_fd, mut ino_wd) = ino_init();
    let mut recorder = ScreenRecorder::new();

    loop {
        let mut redraw = false;

        // 1. Drain active TUI PTY output
        if let Mode::TuiApp(sess) = &mut mode {
            let mut buf = [0u8; 8192];
            loop {
                match std::io::Read::read(&mut sess.child.master, &mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        for &b in &buf[..n] {
                            parser.advance(&mut term, b);
                        }
                        term.jump_live();
                        redraw = true;
                        last_input = Instant::now();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
            if child_exited(sess.child.pid) {
                let return_home = sess.return_to_home;
                mode = Mode::Desktop;
                kb_visible = false;
                ime.clear();
                scale = 5;
                term_cols = cols_for(scale);
                term = Term::new(term_cols, rows_for(false, scale));
                parser = vte::Parser::new();
                if return_home {
                    diting.resume_home();
                }
                redraw = true;
            }
        }

        // 2. Poll input + PTY + camera inotify + diting wakeup pipe
        let mut fds = [libc::pollfd {
            fd: -1,
            events: libc::POLLIN,
            revents: 0,
        }; 6];
        let mut nfds = 0usize;
        if ino_fd >= 0 && ino_wd < 0 {
            ino_wd = ino_rearm(ino_fd);
        }
        let touch_idx = if let Some(t) = touch.as_ref() {
            let idx = nfds;
            fds[nfds].fd = t.raw_fd();
            nfds += 1;
            Some(idx)
        } else {
            None
        };
        let pwr_idx = if let Some(p) = pwr.as_ref() {
            let idx = nfds;
            fds[nfds].fd = p.raw_fd();
            nfds += 1;
            Some(idx)
        } else {
            None
        };
        let tui_idx = if let Mode::TuiApp(sess) = &mode {
            let idx = nfds;
            fds[nfds].fd = sess.child.master.as_raw_fd();
            nfds += 1;
            Some(idx)
        } else {
            None
        };
        let ino_idx = if ino_wd >= 0 && matches!(mode, Mode::Eye) {
            let idx = nfds;
            fds[nfds].fd = ino_fd;
            nfds += 1;
            Some(idx)
        } else {
            None
        };
        let wake_idx = if matches!(mode, Mode::Desktop)
            && let Some(wfd) = diting.wake_fd()
        {
            let idx = nfds;
            fds[nfds].fd = wfd;
            nfds += 1;
            Some(idx)
        } else {
            None
        };
        let vid_wake_idx = if let Mode::VideoPlayer(ref vid) = mode
            && let Some(wfd) = vid.wake_fd()
        {
            let idx = nfds;
            fds[nfds].fd = wfd;
            nfds += 1;
            Some(idx)
        } else {
            None
        };

        let mut timeout: libc::c_int = if matches!(mode, Mode::TuiApp(_)) && term.sync_output {
            10
        } else if redraw {
            0
        } else if matches!(mode, Mode::VideoPlayer(_)) {
            // `baize-video` wakes poll() instantly via `vid_wake_idx`; 100ms lets HUD auto-hide tick cleanly.
            100
        } else if held.is_some() || power_down.is_some() {
            30
        } else if dictation.is_active() {
            50
        } else if matches!(mode, Mode::Eye) {
            if ino_wd >= 0 {
                200
            } else if voice.doc.eye || term_eye.is_some() {
                12
            } else {
                30
            }
        } else if talk_holding {
            125
        } else if matches!(mode, Mode::Desktop) {
            // `diting` surfaces wake poll() instantly via `wake_fd`; only Safe Shell needs 125ms breath ticks.
            if diting.is_active() { 500 } else { 125 }
        } else {
            400
        };
        if recorder.is_active() && timeout > 40 {
            timeout = 40;
        }

        let nready = unsafe { libc::poll(fds.as_mut_ptr(), nfds as libc::nfds_t, timeout) };
        if nready > 0 {
            if let (Some(idx), Some(t_dev)) = (touch_idx, touch.as_mut())
                && fds[idx].revents & libc::POLLIN != 0
            {
                let events = t_dev.poll_all();
                for ev in events {
                    last_input = Instant::now();
                    if blanked {
                        blanked = false;
                        d.dpms(true);
                        redraw = true;
                        continue;
                    }
                    match ev {
                        Touch::Down { slot, x, y } => {
                            if slot == 0 {
                                down_y = y;
                                slide_dx = 0;
                                slide_dy = 0;
                                tui_scroll_accum = 0;
                                voice_bar_hold = false;
                                eye_dismiss_swallow = false;
                            }
                            match &mut mode {
                                Mode::Desktop => {
                                    if diting.is_active() {
                                        let web_ime_on = diting.ime_active();
                                        let kb_mode = KeyboardMode::Web {
                                            single_line: diting.ime_input_type() != "textarea",
                                            has_text: diting.ime_has_text(),
                                        };
                                        let kb_top = kb_mode.top_y(&kg);
                                        if web_ime_on && y >= kb_top {
                                            if slot == 0 {
                                                diting_kb_touch = true;
                                            }
                                            let actions = kb_state.on_down(
                                                w, &kg, &mut kb, &mut ime, &mut dictation,
                                                kb_mode, slot, x, y,
                                            );
                                            for act in actions {
                                                match act {
                                                    KbTouchAction::Commit { text, preedit } => {
                                                        diting.send_ime_composition(&text, &preedit);
                                                    }
                                                    KbTouchAction::Preedit(pre) => {
                                                        diting.send_ime_composition("", &pre);
                                                    }
                                                    KbTouchAction::Pass { ev, repeatable } => {
                                                        dispatch_diting_ime_event(
                                                            &mut diting,
                                                            &mut ime,
                                                            &ev,
                                                        );
                                                        if repeatable {
                                                            held = Some((
                                                                ev,
                                                                Instant::now()
                                                                    + Duration::from_millis(380),
                                                            ));
                                                        }
                                                    }
                                                    KbTouchAction::Dismiss => {
                                                        held = None;
                                                        diting.clear_ime();
                                                    }
                                                    KbTouchAction::None => {}
                                                }
                                            }
                                            redraw = true;
                                        } else if slot == 0 {
                                            diting_kb_touch = false;
                                            diting_last_xy = (x, y);
                                            diting.handle_touch("down", x, y, h);
                                            redraw = true;
                                        }
                                    } else if slot == 0 {
                                        if phone_shell.handle_reply_overlay_tap(x, y) {
                                            redraw = true;
                                        } else if let Some((idx, act)) = phone_shell.hit_action(x, y) {
                                            if !act.app.is_empty() {
                                                if let Err(e) = diting.open_app(
                                                    &act.app,
                                                    &act.label,
                                                    &phone_shell.home_dir,
                                                    w,
                                                    h,
                                                    &phone_shell.cfg,
                                                ) {
                                                    eprintln!("aginx-term: diting open_app failed: {e}");
                                                    phone_shell.show_notice(
                                                        "微应用合成器未就绪 (/run/diting-ui.sock)",
                                                    );
                                                }
                                            } else {
                                                phone_shell.trigger_action(Some(idx), &act);
                                            }
                                            redraw = true;
                                        } else if let Some(wact) = phone_shell.hit_widget_action(x, y) {
                                            phone_shell.trigger_action(None, &wact);
                                            redraw = true;
                                        } else if phone_shell.hit_voice_bar(x, y) {
                                            talk_holding = true;
                                            voice_bar_hold = true;
                                            talk_hold_set();
                                            phone_shell.on_voice_hold_start();
                                            redraw = true;
                                        }
                                    }
                                }
                                Mode::TuiApp(sess) => {
                                    if slot == 0 && y < tui_bar_h + 24 {
                                        sess.toolbar_touch = true;
                                        match tui_toolbar_hit(x, y, w, tui_bar_h) {
                                            Some(TuiToolbarBtn::Back) => {
                                                let prev = std::mem::replace(&mut mode, Mode::Desktop);
                                                if let Mode::TuiApp(s) = prev {
                                                    terminate_child_async(s.child);
                                                    if s.return_to_home {
                                                        diting.resume_home();
                                                    }
                                                }
                                                kb_visible = false;
                                                kb_state.reset(&mut kb);
                                                ime.clear();
                                                scale = 5;
                                                term_cols = cols_for(scale);
                                                term = Term::new(term_cols, rows_for(false, scale));
                                                parser = vte::Parser::new();
                                                redraw = true;
                                            }
                                            Some(TuiToolbarBtn::ToggleKb) => {
                                                kb_visible = !kb_visible;
                                                if !kb_visible {
                                                    kb_state.reset(&mut kb);
                                                }
                                                apply_tui_kb_resize(
                                                    &mut term,
                                                    &sess.child,
                                                    rows_for(kb_visible, scale),
                                                    term_cols,
                                                    &mut canvas,
                                                    pitch,
                                                    w,
                                                    h,
                                                    tui_bar_h,
                                                );
                                                kb_dirty = true;
                                                redraw = true;
                                            }
                                            None => {}
                                        }
                                    } else {
                                        if slot == 0 {
                                            sess.toolbar_touch = false;
                                        }
                                        let kb_mode = KeyboardMode::Tui;
                                        if kb_visible && y >= kb_mode.top_y(&kg) {
                                            let actions = kb_state.on_down(
                                                w, &kg, &mut kb, &mut ime, &mut dictation,
                                                kb_mode, slot, x, y,
                                            );
                                            for act in actions {
                                                match act {
                                                    KbTouchAction::Commit { text, .. } => {
                                                        inject_child(
                                                            &mut sess.child,
                                                            &mut term,
                                                            &mut parser,
                                                            &InputEvent::Text(text),
                                                        );
                                                    }
                                                    KbTouchAction::Pass { ev, repeatable } => {
                                                        inject_child(
                                                            &mut sess.child,
                                                            &mut term,
                                                            &mut parser,
                                                            &ev,
                                                        );
                                                        if repeatable {
                                                            held = Some((
                                                                ev,
                                                                Instant::now()
                                                                    + Duration::from_millis(380),
                                                            ));
                                                        }
                                                    }
                                                    KbTouchAction::Dismiss => {
                                                        held = None;
                                                        kb_visible = false;
                                                        apply_tui_kb_resize(
                                                            &mut term,
                                                            &sess.child,
                                                            rows_for(false, scale),
                                                            term_cols,
                                                            &mut canvas,
                                                            pitch,
                                                            w,
                                                            h,
                                                            tui_bar_h,
                                                        );
                                                    }
                                                    KbTouchAction::Preedit(_)
                                                    | KbTouchAction::None => {}
                                                }
                                            }
                                            kb_dirty = true;
                                            redraw = true;
                                        }
                                    }
                                }
                                Mode::Eye => {
                                    if slot == 0 {
                                        eye_dismiss_swallow = true;
                                        dismiss_eye_mode(
                                            &mut term_eye,
                                            &mut eye_for_app_install,
                                            &mut eye_scan_return,
                                            &mut mode_before_eye,
                                            &mut mode,
                                            &mut diting,
                                            &phone_shell,
                                            &mut canvas,
                                            pitch,
                                            w,
                                            h,
                                            &mut term,
                                            &mut kb_dirty,
                                            &mut redraw,
                                        );
                                    }
                                }
                                Mode::VideoPlayer(_) => {}
                            }
                        }
                        Touch::Move { slot, x, y } => {
                            match &mut mode {
                                Mode::Desktop if diting.is_active() && diting.ime_active() => {
                                    let kb_mode = KeyboardMode::Web {
                                        single_line: diting.ime_input_type() != "textarea",
                                        has_text: diting.ime_has_text(),
                                    };
                                    if kb_state.on_move(&kg, &mut kb, kb_mode, slot, x, y) {
                                        kb_dirty = true;
                                        redraw = true;
                                    }
                                }
                                Mode::TuiApp(_) if kb_visible => {
                                    if kb_state.on_move(&kg, &mut kb, KeyboardMode::Tui, slot, x, y) {
                                        kb_dirty = true;
                                        redraw = true;
                                    }
                                }
                                _ => {}
                            }
                        }
                        Touch::Tap { slot, x, y } => {
                            let tracked_kb = kb_state.is_tracking_slot(slot);
                            if !kb_state.is_repeating() || tracked_kb {
                                held = None;
                            }
                            if slot == 0 && eye_dismiss_swallow {
                                eye_dismiss_swallow = false;
                            } else {
                                match &mut mode {
                                    Mode::Desktop => {
                                        if diting.is_active() {
                                            if tracked_kb || (slot == 0 && diting_kb_touch) {
                                                let (actions, vis) = kb_state.on_up(
                                                    &mut kb, &mut ime, &mut dictation, slot,
                                                );
                                                if vis {
                                                    kb_dirty = true;
                                                }
                                                for act in actions {
                                                    match act {
                                                        KbTouchAction::Commit { text, preedit } => {
                                                            diting.send_ime_composition(&text, &preedit);
                                                        }
                                                        KbTouchAction::Preedit(pre) => {
                                                            diting.send_ime_composition("", &pre);
                                                        }
                                                        KbTouchAction::Pass { ev, .. } => {
                                                            dispatch_diting_ime_event(
                                                                &mut diting,
                                                                &mut ime,
                                                                &ev,
                                                            );
                                                        }
                                                        KbTouchAction::Dismiss => {
                                                            diting.clear_ime();
                                                        }
                                                        KbTouchAction::None => {}
                                                    }
                                                }
                                                if slot == 0 {
                                                    diting_kb_touch = false;
                                                }
                                                redraw = true;
                                            } else if slot == 0 {
                                                diting.handle_touch("up", x, y, h);
                                                redraw = true;
                                            }
                                        } else if slot == 0 && talk_holding {
                                            talk_holding = false;
                                            voice_bar_hold = false;
                                            talk_hold_clear();
                                            phone_shell.on_voice_released();
                                            redraw = true;
                                        }
                                    }
                                    Mode::TuiApp(sess) => {
                                        if tracked_kb {
                                            let (actions, vis) = kb_state.on_up(
                                                &mut kb, &mut ime, &mut dictation, slot,
                                            );
                                            let had_actions = !actions.is_empty();
                                            for act in actions {
                                                match act {
                                                    KbTouchAction::Commit { text, .. } => {
                                                        inject_child(
                                                            &mut sess.child,
                                                            &mut term,
                                                            &mut parser,
                                                            &InputEvent::Text(text),
                                                        );
                                                    }
                                                    KbTouchAction::Pass { ev, .. } => {
                                                        inject_child(
                                                            &mut sess.child,
                                                            &mut term,
                                                            &mut parser,
                                                            &ev,
                                                        );
                                                    }
                                                    KbTouchAction::Dismiss => {
                                                        kb_visible = false;
                                                        kb_state.reset(&mut kb);
                                                        apply_tui_kb_resize(
                                                            &mut term,
                                                            &sess.child,
                                                            rows_for(false, scale),
                                                            term_cols,
                                                            &mut canvas,
                                                            pitch,
                                                            w,
                                                            h,
                                                            tui_bar_h,
                                                        );
                                                    }
                                                    KbTouchAction::Preedit(_)
                                                    | KbTouchAction::None => {}
                                                }
                                            }
                                            if vis || had_actions {
                                                kb_dirty = true;
                                                redraw = true;
                                            }
                                        }
                                        if slot == 0 {
                                            let kb_bot = if kb_visible {
                                                KeyboardMode::Tui.top_y(&kg)
                                            } else {
                                                h
                                            };
                                            let was_toolbar_touch = sess.toolbar_touch;
                                            sess.toolbar_touch = false;
                                            if !was_toolbar_touch
                                                && !tracked_kb
                                                && down_y >= tui_bar_h + 24
                                                && y >= tui_bar_h + 24
                                                && y < kb_bot
                                                && down_y < kb_bot
                                            {
                                                kb_visible = !kb_visible;
                                                if !kb_visible {
                                                    kb_state.reset(&mut kb);
                                                }
                                                apply_tui_kb_resize(
                                                    &mut term,
                                                    &sess.child,
                                                    rows_for(kb_visible, scale),
                                                    term_cols,
                                                    &mut canvas,
                                                    pitch,
                                                    w,
                                                    h,
                                                    tui_bar_h,
                                                );
                                                kb_dirty = true;
                                                redraw = true;
                                            }
                                        }
                                    }
                                    Mode::Eye => {
                                        if slot == 0 {
                                            dismiss_eye_mode(
                                                &mut term_eye,
                                                &mut eye_for_app_install,
                                                &mut eye_scan_return,
                                                &mut mode_before_eye,
                                                &mut mode,
                                                &mut diting,
                                                &phone_shell,
                                                &mut canvas,
                                                pitch,
                                                w,
                                                h,
                                                &mut term,
                                                &mut kb_dirty,
                                                &mut redraw,
                                            );
                                        }
                                    }
                                    Mode::VideoPlayer(vid) => {
                                        if slot == 0 {
                                            match vid.handle_tap(x, y) {
                                                media_player::VideoTouchOutcome::Close => {
                                                    let ret = vid.return_app.take();
                                                    let prev = std::mem::replace(&mut mode, Mode::Desktop);
                                                    drop(prev);
                                                    if let Some((aid, atitle)) = ret {
                                                        let _ = diting.open_app(
                                                            &aid,
                                                            &atitle,
                                                            &phone_shell.home_dir,
                                                            w,
                                                            h,
                                                            &phone_shell.cfg,
                                                        );
                                                    } else {
                                                        diting.resume_home();
                                                    }
                                                    redraw = true;
                                                }
                                                media_player::VideoTouchOutcome::Redraw => {
                                                    redraw = true;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        Touch::Up { slot, .. } => {
                            let tracked_kb = kb_state.is_tracking_slot(slot);
                            if !kb_state.is_repeating() || tracked_kb {
                                held = None;
                            }
                            if slot == 0 && eye_dismiss_swallow {
                                eye_dismiss_swallow = false;
                            } else {
                                match &mut mode {
                                    Mode::Desktop => {
                                        if diting.is_active() {
                                            if tracked_kb || (slot == 0 && diting_kb_touch) {
                                                let (actions, vis) = kb_state.on_up(
                                                    &mut kb, &mut ime, &mut dictation, slot,
                                                );
                                                if vis {
                                                    kb_dirty = true;
                                                }
                                                for act in actions {
                                                    match act {
                                                        KbTouchAction::Commit { text, preedit } => {
                                                            diting.send_ime_composition(&text, &preedit);
                                                        }
                                                        KbTouchAction::Preedit(pre) => {
                                                            diting.send_ime_composition("", &pre);
                                                        }
                                                        KbTouchAction::Pass { ev, .. } => {
                                                            dispatch_diting_ime_event(
                                                                &mut diting,
                                                                &mut ime,
                                                                &ev,
                                                            );
                                                        }
                                                        KbTouchAction::Dismiss => {
                                                            diting.clear_ime();
                                                        }
                                                        KbTouchAction::None => {}
                                                    }
                                                }
                                                if slot == 0 {
                                                    diting_kb_touch = false;
                                                }
                                                redraw = true;
                                            } else if slot == 0 {
                                                let (lx, ly) = diting_last_xy;
                                                diting.handle_touch("up", lx, ly, h);
                                                redraw = true;
                                            }
                                        } else if slot == 0 && talk_holding {
                                            talk_holding = false;
                                            voice_bar_hold = false;
                                            talk_hold_clear();
                                            phone_shell.on_voice_released();
                                            redraw = true;
                                        }
                                    }
                                    Mode::TuiApp(sess) => {
                                        if slot == 0 {
                                            sess.toolbar_touch = false;
                                        }
                                        if tracked_kb {
                                            let (actions, vis) = kb_state.on_up(
                                                &mut kb, &mut ime, &mut dictation, slot,
                                            );
                                            let had_actions = !actions.is_empty();
                                            for act in actions {
                                                match act {
                                                    KbTouchAction::Commit { text, .. } => {
                                                        inject_child(
                                                            &mut sess.child,
                                                            &mut term,
                                                            &mut parser,
                                                            &InputEvent::Text(text),
                                                        );
                                                    }
                                                    KbTouchAction::Pass { ev, .. } => {
                                                        inject_child(
                                                            &mut sess.child,
                                                            &mut term,
                                                            &mut parser,
                                                            &ev,
                                                        );
                                                    }
                                                    KbTouchAction::Dismiss => {
                                                        kb_visible = false;
                                                        kb_state.reset(&mut kb);
                                                        apply_tui_kb_resize(
                                                            &mut term,
                                                            &sess.child,
                                                            rows_for(false, scale),
                                                            term_cols,
                                                            &mut canvas,
                                                            pitch,
                                                            w,
                                                            h,
                                                            tui_bar_h,
                                                        );
                                                    }
                                                    KbTouchAction::Preedit(_)
                                                    | KbTouchAction::None => {}
                                                }
                                            }
                                            if vis || had_actions {
                                                kb_dirty = true;
                                                redraw = true;
                                            }
                                        }
                                    }
                                    Mode::Eye => {}
                                    Mode::VideoPlayer(_) => {}
                                }
                            }
                        }
                        Touch::Drag(dy, dx) => {
                            if !kb_state.is_repeating() {
                                held = None;
                            }
                            match &mut mode {
                                Mode::Desktop => {
                                    if diting.is_active() {
                                        if !diting_kb_touch && !kb_state.is_tracking_slot(0) {
                                            let nx = (diting_last_xy.0 as isize + dx)
                                                .clamp(0, w.saturating_sub(1) as isize)
                                                as usize;
                                            let ny = (diting_last_xy.1 as isize + dy)
                                                .clamp(0, h.saturating_sub(1) as isize)
                                                as usize;
                                            diting_last_xy = (nx, ny);
                                            diting.handle_touch("move", nx, ny, h);
                                        }
                                    } else if talk_holding {
                                        slide_dx = slide_dx.saturating_add(dx);
                                        slide_dy = slide_dy.saturating_add(dy);
                                        let cancel_px = if voice_bar_hold {
                                            220
                                        } else {
                                            SLIDE_CANCEL_PX
                                        };
                                        if slide_dx.abs() > cancel_px
                                            || slide_dy.abs() > cancel_px
                                        {
                                            talk_holding = false;
                                            voice_bar_hold = false;
                                            talk_hold_clear();
                                            redraw = true;
                                        }
                                    }
                                }
                                Mode::TuiApp(sess) => {
                                    let kb_bot = if kb_visible {
                                        KeyboardMode::Tui.top_y(&kg)
                                    } else {
                                        h
                                    };
                                    if down_y < kb_bot {
                                        let cg = term_cell_geom(w, scale);
                                        tui_scroll_accum = tui_scroll_accum.saturating_add(dy);
                                        let step = cg.stride as isize;
                                        let lines = tui_scroll_accum / step;
                                        if lines != 0 {
                                            tui_scroll_accum -= lines * step;
                                            if term.is_alt_screen() {
                                                let wheel_up = lines > 0;
                                                let count = lines.unsigned_abs().min(6);
                                                let col = (term.cols / 2).max(1);
                                                let row = (term.rows / 2).max(1);
                                                for _ in 0..count {
                                                    if term.mouse_tracking {
                                                        let btn = if wheel_up { 64 } else { 65 };
                                                        if term.mouse_sgr {
                                                            let seq = format!("\x1b[<{btn};{col};{row}M");
                                                            let _ = sess.child.master.write_all(seq.as_bytes());
                                                        } else {
                                                            let raw = [
                                                                0x1b,
                                                                b'[',
                                                                b'M',
                                                                (btn + 32) as u8,
                                                                (col.min(223) + 32) as u8,
                                                                (row.min(223) + 32) as u8,
                                                            ];
                                                            let _ = sess.child.master.write_all(&raw);
                                                        }
                                                    } else {
                                                        let ev = InputEvent::Key(input::KeyEvent::Arrow(
                                                            if wheel_up { input::Dir::Up } else { input::Dir::Down },
                                                        ));
                                                        inject_child(&mut sess.child, &mut term, &mut parser, &ev);
                                                    }
                                                }
                                            } else {
                                                term.scroll_view(lines);
                                            }
                                            redraw = true;
                                        }
                                    }
                                }
                                Mode::Eye => {}
                                Mode::VideoPlayer(_) => {}
                            }
                        }
                    }
                }
            }
            if let (Some(idx), Some(p_dev)) = (pwr_idx, pwr.as_mut())
                && fds[idx].revents & libc::POLLIN != 0
            {
                for (code, down) in p_dev.poll() {
                    last_input = Instant::now();
                    if code != KEY_POWER {
                        continue;
                    }
                    if down {
                        power_down = Some(Instant::now());
                    } else if let Some(t) = power_down.take()
                        && t.elapsed() < POWER_HOLD
                    {
                        blanked = !blanked;
                        d.dpms(!blanked);
                        if !blanked {
                            redraw = true;
                        }
                    }
                }
            }
            if let Some(idx) = tui_idx
                && fds[idx].revents & (libc::POLLIN | libc::POLLHUP) != 0
            {
                redraw = true;
            }
            if let Some(idx) = ino_idx
                && fds[idx].revents & libc::POLLIN != 0
            {
                ino_drain(ino_fd);
            }
            if let Some(idx) = wake_idx
                && fds[idx].revents & libc::POLLIN != 0
            {
                diting.drain_wake();
            }
            if let Some(idx) = vid_wake_idx
                && fds[idx].revents & libc::POLLIN != 0
                && let Mode::VideoPlayer(ref vid) = mode
            {
                vid.drain_wake();
            }
        }

        // 3. Power hold shutdown & non-Desktop idle blank
        if let Some(t) = power_down
            && t.elapsed() >= POWER_HOLD {
                power_off(&mut d, &font, &mut canvas, blanked);
            }
        if !blanked
            && last_input.elapsed() >= IDLE_BLANK
            && !matches!(mode, Mode::Desktop | Mode::VideoPlayer(_))
        {
            blanked = true;
            d.dpms(false);
        }

        // 4. Key hold-to-repeat (both TUI PTY & Web IME)
        if let Some((ev, next)) = &mut held
            && Instant::now() >= *next {
                match &mut mode {
                    Mode::Desktop if diting.is_active() && diting.ime_active() => {
                        dispatch_diting_ime_event(&mut diting, &mut ime, ev);
                    }
                    Mode::TuiApp(sess) => {
                        inject_child(&mut sess.child, &mut term, &mut parser, ev);
                    }
                    _ => {}
                }
                *next = Instant::now() + Duration::from_millis(60);
                redraw = true;
            }

        // 4b. Poll keyboard-integrated voice dictation result
        let (dict_changed, dict_text) = dictation.poll();
        if dict_changed {
            kb_dirty = true;
            redraw = true;
        }
        if let Some(text) = dict_text {
            match &mut mode {
                Mode::Desktop if diting.is_active() && diting.ime_active() => {
                    if ime.is_composing() {
                        ime.clear();
                    }
                    diting.send_ime_composition(&text, "");
                }
                Mode::TuiApp(sess) => {
                    inject_child(
                        &mut sess.child,
                        &mut term,
                        &mut parser,
                        &InputEvent::Text(text),
                    );
                }
                _ => {}
            }
            kb_dirty = true;
            redraw = true;
        }

        // 5. Voice face & eye flag transitions
        let face = voice.poll();
        if face {
            last_input = Instant::now();
            if blanked {
                blanked = false;
                d.dpms(true);
            }
            redraw = true;
        }
        if voice.alive && term_eye.is_some() && !eye_for_app_install {
            term_eye_stop(&mut term_eye);
            if matches!(mode, Mode::Eye) {
                mode = mode_before_eye
                    .take()
                    .map(|m| *m)
                    .unwrap_or(Mode::Desktop);
                fill_rect(&mut canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
                kb_dirty = true;
                term.mark_all();
            }
            redraw = true;
        }
        let eye_on = voice.alive && voice.doc.eye;
        if eye_on != eye_on_prev {
            eye_on_prev = eye_on;
            if eye_on {
                mode_before_eye = Some(Box::new(std::mem::replace(&mut mode, Mode::Eye)));
            } else {
                mode = mode_before_eye
                    .take()
                    .map(|m| *m)
                    .unwrap_or(Mode::Desktop);
                // Mode::Eye draws viewfinder frames and the bottom badge directly onto `canvas`,
                // clobbering the TUI top toolbar and bottom rows. Force a complete repaint.
                fill_rect(&mut canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
                kb_dirty = true;
                term.mark_all();
            }
            redraw = true;
        }
        if matches!(mode, Mode::Eye) {
            let (_, _, eye_w, eye_h) = lg.eye_box();
            let eye = voice.poll_eye(eye_w as u32, eye_h as u32, term_eye.is_some());
            if face || eye {
                last_input = Instant::now();
                if blanked {
                    blanked = false;
                    d.dpms(true);
                }
                redraw = true;
            }
        }

        // 6. TermEye QR scanner lifecycle (Web Desktop "扫码安装" & pair code)
        let mut te_exit: Option<TermEyeExit> = None;
        if let Some(te) = term_eye.as_mut() {
            if te.since.elapsed() >= Duration::from_secs(TEYE_VIEW_SECS) {
                te_exit = Some(TermEyeExit::GiveUp("未扫描到二维码"));
            } else {
                match te.child.try_wait() {
                    Ok(Some(_)) => {
                        if te.retries >= TEYE_RETRIES || term_eye_respawn(te).is_err() {
                            te_exit = Some(TermEyeExit::GiveUp("相机掉线，取景关闭"));
                        }
                    }
                    Err(_) => {
                        te_exit = Some(TermEyeExit::GiveUp("相机异常，取景关闭"));
                    }
                    Ok(None) => {
                        if let Some(mut dec) = te.dec.take() {
                            match dec.try_wait() {
                                Ok(Some(st)) => {
                                    if st.success() {
                                        let mut out = String::new();
                                        if let Some(mut r) = dec.stdout.take() {
                                            let _ = std::io::Read::read_to_string(&mut r, &mut out);
                                        }
                                        let payloads: Vec<String> = out
                                            .lines()
                                            .map(|l| l.trim().to_string())
                                            .filter(|l| !l.is_empty())
                                            .collect();
                                        if !payloads.is_empty() {
                                            te_exit = Some(TermEyeExit::Hit(payloads));
                                        }
                                    }
                                }
                                Ok(None) => te.dec = Some(dec),
                                Err(_) => {}
                            }
                        }
                        let mtime = std::fs::metadata(VOICE_EYE).and_then(|m| m.modified()).ok();
                        match mtime {
                            Some(t) if Some(t) != te.mtime => {
                                te.mtime = Some(t);
                                te.mtime_seen = Instant::now();
                                if te.last_qr.elapsed() >= TEYE_QR_EVERY && te.dec.is_none() {
                                    te.last_qr = Instant::now();
                                    if let Ok(c) = std::process::Command::new("/var/bin/aginx-qr")
                                        .arg(VOICE_EYE)
                                        .stdout(std::process::Stdio::piped())
                                        .stderr(std::process::Stdio::null())
                                        .spawn()
                                    {
                                        te.dec = Some(c);
                                    }
                                }
                            }
                            _ => {
                                let stuck = if te.mtime.is_none() {
                                    2 * TEYE_STUCK_SECS
                                } else {
                                    TEYE_STUCK_SECS
                                };
                                if te.mtime_seen.elapsed() >= Duration::from_secs(stuck) {
                                    if te.retries >= TEYE_RETRIES {
                                        te_exit = Some(TermEyeExit::GiveUp("取景卡住，已关闭"));
                                    } else {
                                        let _ = term_eye_respawn(te);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(exit) = te_exit {
            let was_app_scan = eye_for_app_install;
            let ret_app = eye_scan_return.take();
            eye_for_app_install = false;
            term_eye_stop(&mut term_eye);
            if matches!(mode, Mode::Eye) {
                mode = mode_before_eye
                    .take()
                    .map(|m| *m)
                    .unwrap_or(Mode::Desktop);
                fill_rect(&mut canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
                kb_dirty = true;
                term.mark_all();
            }
            let mut opened_override = false;
            match exit {
                TermEyeExit::Hit(payloads) => {
                    if let Some(agent_qr) = payloads
                        .iter()
                        .find(|p| jianmu_host::is_agent_peer_qr(p))
                        .cloned()
                    {
                        match jianmu_host::add_peer_from_qr(&phone_shell.home_dir, &agent_qr) {
                            Ok(peer) => {
                                let _ = diting.open_app(
                                    "jianmu",
                                    "建木",
                                    &phone_shell.home_dir,
                                    w,
                                    h,
                                    &phone_shell.cfg,
                                );
                                diting.show_toast(format!("已扫码添加好友「{}」", peer.name));
                                opened_override = true;
                            }
                            Err(e) => {
                                diting.show_toast(format!("添加好友失败: {e}"));
                            }
                        }
                    } else if let Some(mail_qr) = payloads
                        .iter()
                        .find(|p| mail_host::is_mail_auth_qr(p))
                        .cloned()
                    {
                        diting.show_toast("正在验证并授权邮箱…");
                        let home_clone = phone_shell.home_dir.clone();
                        std::thread::spawn(move || match mail_host::mail_auth_from_qr(&home_clone, &mail_qr) {
                            Ok(acc) => {
                                let _ = std::fs::write(
                                    home_clone.join("ui/.open_app"),
                                    serde_json::json!({
                                        "app": "mail",
                                        "title": "邮箱",
                                        "toast": format!("邮箱授权成功：{}", acc.email)
                                    })
                                    .to_string(),
                                );
                            }
                            Err(err) => {
                                eprintln!("aginx-term: qr mail auth failed: {err}");
                                let _ = std::fs::write(
                                    home_clone.join("ui/.open_app"),
                                    serde_json::json!({
                                        "app": "mail",
                                        "title": "邮箱",
                                        "toast": format!("邮箱授权失败: {err}")
                                    })
                                    .to_string(),
                                );
                            }
                        });
                    } else if let Some(gzh_qr) = payloads
                        .iter()
                        .find(|p| gzh_host::is_gzh_auth_qr(p))
                        .cloned()
                    {
                        diting.show_toast("正在验证并绑定公众号…");
                        let home_clone = phone_shell.home_dir.clone();
                        std::thread::spawn(move || match gzh_host::gzh_auth_from_qr(&home_clone, &gzh_qr) {
                            Ok(acc) => {
                                let _ = std::fs::write(
                                    home_clone.join("ui/.open_app"),
                                    serde_json::json!({
                                        "app": "gzh",
                                        "title": "公众号助手",
                                        "toast": format!("公众号绑定成功：{}", acc.nickname)
                                    })
                                    .to_string(),
                                );
                            }
                            Err(err) => {
                                eprintln!("aginx-term: qr gzh auth failed: {err}");
                                let _ = std::fs::write(
                                    home_clone.join("ui/.open_app"),
                                    serde_json::json!({
                                        "app": "gzh",
                                        "title": "公众号助手",
                                        "toast": format!("公众号绑定失败: {err}")
                                    })
                                    .to_string(),
                                );
                            }
                        });
                    } else if let Some(qr_payload) = payloads
                        .iter()
                        .find(|p| apps_host::is_app_install_qr(p))
                        .cloned()
                    {
                        diting.show_toast("正在安全验检并安装微应用…");
                        let home_clone = phone_shell.home_dir.clone();
                        std::thread::spawn(move || {
                            if let Err(err) =
                                apps_host::install_app_from_qr(&home_clone, &qr_payload)
                            {
                                eprintln!("aginx-term: qr app install failed: {err}");
                                let _ = std::fs::write(
                                    home_clone.join("ui/.open_app"),
                                    serde_json::json!({ "toast": format!("扫码安装失败: {err}") })
                                        .to_string(),
                                );
                            }
                        });
                    } else if let Some(pair_payload) = pick_pair_payload(&payloads) {
                        diting.show_toast("正在配网…");
                        pair_job = spawn_pair_apply(&pair_payload);
                    } else {
                        diting.show_toast("未识别为白泽好友、微应用或配网二维码");
                    }
                }
                TermEyeExit::GiveUp(msg) => {
                    diting.show_toast(msg);
                }
            }
            if was_app_scan && !opened_override {
                if let Some((aid, atitle)) = ret_app {
                    let _ = diting.open_app(
                        &aid,
                        &atitle,
                        &phone_shell.home_dir,
                        w,
                        h,
                        &phone_shell.cfg,
                    );
                } else {
                    diting.resume_home();
                }
            }
            redraw = true;
        }
        if let Some(mut job) = pair_job.take() {
            match job.child.try_wait() {
                Ok(Some(st)) => {
                    if st.success() {
                        diting.show_toast("配网完成");
                    } else {
                        diting.show_toast("配网失败，请重试");
                    }
                    redraw = true;
                }
                Ok(None) if job.since.elapsed() >= PAIR_JOB_BUDGET => {
                    let _ = job.child.kill();
                    let _ = job.child.wait();
                    diting.show_toast("配网超时");
                    redraw = true;
                }
                Ok(None) => pair_job = Some(job),
                Err(_) => {}
            }
        }

        // 7. CPU affinity parking while eye streams
        let eye_streaming = voice.doc.eye || term_eye.is_some();
        if eye_streaming != eye_parked {
            eye_parked = eye_streaming;
            set_eye_affinity(eye_parked);
        }

        // 8. Cursor blink, breath, clock, Phone Shell & diting poll
        if last_blink.elapsed() > Duration::from_millis(500) {
            blink_on = !blink_on;
            last_blink = Instant::now();
            if matches!(mode, Mode::TuiApp(_)) && term.view_offset == 0 {
                term.mark_row(term.cursor_y);
            }
        }
        if matches!(mode, Mode::Desktop)
            && !diting.is_active()
            && last_breath.elapsed() >= Duration::from_millis(125)
        {
            last_breath = Instant::now();
            breath_tick = (breath_tick + 1) % 32;
            redraw = true;
        }
        if matches!(mode, Mode::Desktop) && clock_at.elapsed() >= Duration::from_secs(15) {
            let next = read_clock(&tz);
            if next.time != clock.time || next.date != clock.date {
                clock = next;
                redraw = true;
            }
            clock_at = Instant::now();
        }
        if phone_shell.poll() {
            redraw = true;
        }
        if phone_shell.take_screen_wake() {
            last_input = Instant::now();
            if blanked {
                blanked = false;
                d.dpms(true);
            }
            redraw = true;
        }
        if matches!(mode, Mode::Desktop) {
            let (d_changed, host_actions) = diting.poll_with_host(
                &mut phone_shell,
                &clock.time,
                &clock.date,
                boot_state_has_internet(),
                w,
                h,
            );
            if d_changed {
                redraw = true;
            }
            for act in host_actions {
                match act {
                    diting_host::HostAction::VoiceHold(active) => {
                        if active {
                            talk_holding = true;
                            voice_bar_hold = true;
                            talk_hold_set();
                            phone_shell.on_voice_hold_start();
                        } else if talk_holding {
                            talk_holding = false;
                            voice_bar_hold = false;
                            talk_hold_clear();
                            phone_shell.on_voice_released();
                        }
                        redraw = true;
                    }
                    diting_host::HostAction::ToggleDictation => {
                        dictation.on_mic_down();
                        kb_dirty = true;
                        redraw = true;
                    }
                    diting_host::HostAction::OpenTuiApp {
                        id: _,
                        title,
                        exec,
                        cwd,
                        env,
                    } => {
                        diting.close();
                        let bin0 = exec.first().map(String::as_str).unwrap_or("");
                        scale = if bin0.ends_with("/sh") || bin0.ends_with("/bash") {
                            4
                        } else {
                            3
                        };
                        kb_visible = true;
                        kb.set_pinyin(false);
                        term_cols = cols_for(scale);
                        let nr = rows_for(true, scale);
                        term = Term::new(term_cols, nr);
                        parser = vte::Parser::new();
                        ime.clear();
                        dictation.cancel();
                        let argv_refs: Vec<&str> = exec.iter().map(String::as_str).collect();
                        match spawn_shell_in(
                            term_cols as u16,
                            nr as u16,
                            &argv_refs,
                            Some(cwd.as_str()),
                            &env,
                        ) {
                            Ok(child) => {
                                mode = Mode::TuiApp(TuiSession {
                                    child,
                                    title,
                                    return_to_home: true,
                                    toolbar_touch: false,
                                });
                                fill_rect(
                                    &mut canvas,
                                    pitch,
                                    w,
                                    h,
                                    0,
                                    0,
                                    w as i32,
                                    h as i32,
                                    BG,
                                );
                                kb_dirty = true;
                                redraw = true;
                            }
                            Err(e) => {
                                eprintln!("aginx-term: open TUI app spawn failed: {e}");
                                kb_visible = false;
                                diting.resume_home();
                                diting.show_toast(format!("启动失败: {e}"));
                                redraw = true;
                            }
                        }
                    }
                    diting_host::HostAction::OpenVideo {
                        path,
                        title,
                        return_app,
                    } => {
                        diting.close();
                        match media_player::VideoSession::open(
                            path,
                            title,
                            return_app.clone(),
                            w,
                            h,
                        ) {
                            Ok(vid) => {
                                mode = Mode::VideoPlayer(Box::new(vid));
                                redraw = true;
                            }
                            Err(e) => {
                                eprintln!("aginx-term: open video failed: {e}");
                                if let Some((aid, atitle)) = return_app {
                                    let _ = diting.open_app(
                                        &aid,
                                        &atitle,
                                        &phone_shell.home_dir,
                                        w,
                                        h,
                                        &phone_shell.cfg,
                                    );
                                } else {
                                    diting.resume_home();
                                }
                                diting.show_toast(format!("无法播放视频: {e}"));
                                redraw = true;
                            }
                        }
                    }
                    diting_host::HostAction::ScanInstall { return_app } => {
                        if term_eye.is_none() {
                            diting.close();
                            let r = Render { font: &font, w, h, pitch };
                            r.eye(&mut canvas[..], &voice, &lg);
                            d.back_buf().copy_from_slice(&canvas);
                            d.present();
                            match term_eye_spawn() {
                                Ok(te) => {
                                    term_eye = Some(te);
                                    eye_for_app_install = true;
                                    eye_scan_return = return_app;
                                    mode = Mode::Eye;
                                    redraw = true;
                                }
                                Err(e) => {
                                    eprintln!("aginx-term: scan_install eye spawn {e}");
                                    if let Some((aid, atitle)) = return_app {
                                        let _ = diting.open_app(
                                            &aid,
                                            &atitle,
                                            &phone_shell.home_dir,
                                            w,
                                            h,
                                            &phone_shell.cfg,
                                        );
                                    } else {
                                        diting.resume_home();
                                    }
                                    diting.show_toast("相机未能启动，请重试");
                                    redraw = true;
                                }
                            }
                        }
                    }
                }
            }
            if let Some(alert) = diting.take_inbound_alert() {
                if blanked {
                    blanked = false;
                    d.dpms(true);
                    last_input = Instant::now();
                }
                if alert.play_sound {
                    jianmu_host::play_notify_chime();
                }
                if alert.show_toast {
                    diting.show_toast(format!("建木 · {}：{}", alert.sender, alert.preview));
                }
                redraw = true;
            }
        }

        if let Mode::VideoPlayer(ref mut vid) = mode {
            let dirty = vid.take_dirty();
            let hid = vid.check_hud_autohide();
            if dirty || hid {
                redraw = true;
            }
        }
        let web_ime_now = matches!(mode, Mode::Desktop) && diting.is_active() && diting.ime_active();
        if web_ime_now && !web_ime_was_active {
            // Default Web inputs to full-sentence Chinese Pinyin (user can tap 🌐 anytime)
            kb_state.reset(&mut kb);
            held = None;
            kb.set_pinyin(true);
            ime.clear();
            let kb_h = KeyboardMode::Web {
                single_line: true,
                has_text: false,
            }
            .total_height(h, &kg);
            diting.notify_ime_shown(kb_h);
            redraw = true;
        } else if !web_ime_now && web_ime_was_active {
            kb_state.reset(&mut kb);
            held = None;
            diting_kb_touch = false;
            ime.clear();
            dictation.cancel();
            if matches!(mode, Mode::Desktop) && diting.is_active() {
                diting.notify_ime_hidden();
            }
            redraw = true;
        }
        web_ime_was_active = web_ime_now;

        // 9. Present frame (honor synchronized output ?2026h for up to 40ms to prevent TUI tearing)
        let sync_hold = if matches!(mode, Mode::TuiApp(_)) && term.sync_output {
            let started = *sync_wait_since.get_or_insert_with(Instant::now);
            started.elapsed() < Duration::from_millis(40)
        } else {
            sync_wait_since = None;
            false
        };
        if !blanked && !sync_hold && (redraw || term.dirty) {
            term.dirty = false;
            let r = Render { font: &font, w, h, pitch };
            let buf = &mut canvas[..];
            let mut direct = false;
            match &mut mode {
                Mode::Desktop => {
                    let level = if breath_tick <= 16 {
                        breath_tick
                    } else {
                        32 - breath_tick
                    };
                    if diting.is_active() {
                        let ime_on = diting.ime_active();
                        let kb_mode = KeyboardMode::Web {
                            single_line: diting.ime_input_type() != "textarea",
                            has_text: diting.ime_has_text(),
                        };
                        let clip_bottom = if ime_on
                            && !diting.is_mini_menu_open()
                            && !diting.has_toast()
                        {
                            Some(kb_mode.top_y(&kg))
                        } else {
                            None
                        };
                        diting.composite_clipped(
                            buf,
                            pitch,
                            w,
                            h,
                            &font,
                            &phone_shell.cfg,
                            &clock.time,
                            phone_ui::live_net_ok(
                                boot_state_has_internet(),
                                &phone_shell.net_warn_path,
                            ),
                            clip_bottom,
                        );
                        if ime_on {
                            ime_ui::paint_keyboard(
                                buf,
                                pitch,
                                w,
                                h,
                                &font,
                                &kg,
                                &kb,
                                &ime,
                                &dictation,
                                &phone_shell.cfg,
                                kb_mode,
                            );
                        }
                    } else if diting.is_fallback_shell() {
                        phone_shell.render(
                            buf,
                            pitch,
                            w,
                            h,
                            &font,
                            &clock.time,
                            boot_state_has_internet(),
                            level,
                            breath_tick,
                            talk_holding,
                        );
                    } else {
                        fill_rect(buf, pitch, w, h, 0, 0, w as i32, h as i32, 0x000A_2138);
                    }
                }
                Mode::VideoPlayer(vid) => {
                    direct = true;
                    vid.render(d.back_buf(), pitch, w, h, &font);
                }
                Mode::Eye => {
                    direct = voice.blit_eye_raw(d.back_buf(), pitch, w, h);
                    if !direct {
                        r.eye(buf, &voice, &lg);
                    }
                    let label = if term_eye.is_some() {
                        "对准二维码 · 轻触退出"
                    } else {
                        "镜头开着 · 轻触关闭"
                    };
                    if direct {
                        r.eye_badge(d.back_buf(), &phone_shell.cfg, label);
                    } else {
                        r.eye_badge(buf, &phone_shell.cfg, label);
                    }
                }
                Mode::TuiApp(sess) => {
                    let cg = term_cell_geom(w, scale);
                    let outer_bg = term.canvas_bg();
                    if kb_dirty {
                        let clear_bot = if kb_visible { area_bottom(true) } else { h };
                        fill_rect(
                            buf,
                            pitch,
                            w,
                            h,
                            0,
                            tui_bar_h as i32,
                            w as i32,
                            clear_bot.saturating_sub(tui_bar_h) as i32,
                            outer_bg,
                        );
                        term.mark_all();
                    } else {
                        // Keep top & bottom micro-padding strips matched to TUI background
                        if area_top > tui_bar_h {
                            fill_rect(
                                buf,
                                pitch,
                                w,
                                h,
                                0,
                                tui_bar_h as i32,
                                w as i32,
                                (area_top - tui_bar_h) as i32,
                                outer_bg,
                            );
                        }
                        let grid_bot = area_top + term.rows * cg.stride;
                        let term_bot = area_bottom(kb_visible);
                        if term_bot > grid_bot {
                            fill_rect(
                                buf,
                                pitch,
                                w,
                                h,
                                0,
                                grid_bot as i32,
                                w as i32,
                                (term_bot - grid_bot) as i32,
                                outer_bg,
                            );
                        }
                    }
                    r.terminal(buf, &term, area_top, scale, blink_on, cg);
                    if kb_dirty {
                        r.tui_toolbar(buf, tui_bar_h, &sess.title, kb_visible, &phone_shell.cfg);
                        if kb_visible {
                            ime_ui::paint_keyboard(
                                buf,
                                pitch,
                                w,
                                h,
                                &font,
                                &kg,
                                &kb,
                                &ime,
                                &dictation,
                                &phone_shell.cfg,
                                KeyboardMode::Tui,
                            );
                        }
                    }
                }
            }
            term.clear_row_dirty();
            kb_dirty = false;
            if !direct {
                d.back_buf().copy_from_slice(&canvas);
            }
            if recorder.is_active() {
                let src: &[u32] = if direct { d.back_buf() } else { &canvas };
                recorder.push_frame(src, 38);
            }
            let t0 = Instant::now();
            d.present();
            let el = t0.elapsed();
            if el > Duration::from_millis(25) {
                eprintln!("aginx-term: slow present {}ms", el.as_millis());
            }
        }

        // 10. On-demand live framebuffer screenshot dump & async screen recorder
        if std::path::Path::new("/run/aginx-term.dump").exists() {
            let _ = std::fs::remove_file("/run/aginx-term.dump");
            let dump_src: &[u32] = if matches!(mode, Mode::VideoPlayer(_) | Mode::Eye) {
                d.front_buf()
            } else {
                &canvas
            };
            match ppm_dump("/run/aginx-term.ppm", dump_src, w, h, pitch) {
                Ok(()) => eprintln!("aginx-term: dumped /run/aginx-term.ppm"),
                Err(e) => eprintln!("aginx-term: dump: {e}"),
            }
        }
        recorder.poll_control(w, h, pitch);
        if recorder.is_active() && !blanked {
            recorder.push_frame(&canvas, 180);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_from_parts_formats_time_and_weekday() {
        let c = clock_from_parts(9, 5, 12, 27, 0);
        assert_eq!(c.time, "9:05");
        assert_eq!(c.date, "12月27日 周日");
    }
}
