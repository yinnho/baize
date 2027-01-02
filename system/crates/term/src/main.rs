//! `aginx-term` — L3 Phone Shell DRM host for `baize`.
//!
//! Three explicit modes (zero legacy Gen-2 `Home`/`Cam`/`Photos`/`Settings`/`Install` bloat):
//! - `Mode::Desktop`: Fullscreen `diting` Web Desktop (`/home/ui/home/index.html` + sandboxed
//!   mini-apps + Unified System Keyboard on `<input>` focus) with minimal 2-button recovery.
//! - `Mode::TuiApp(TuiSession)`: Native ARM64-musl CLI/TUI apps (`Claude Code`, `Grok`, `Codex`,
//!   `终端`) with punch-hole-safe top bar (`< 返回` | title | `收起键盘`/`弹出键盘`), Unified
//!   System Keyboard + Pinyin IME, and auto-SOCKS5 proxy (`127.0.0.1:8800`).
//! - `Mode::Eye`: On-demand fullscreen QR scanner (`BAIZEAPP1:` / `baize://install` / `agent://` /
//!   mail/gzh auth / `WIFI:`).
//! - `Mode::VideoPlayer`: Hardware-paced MP4/H.264/AAC player.
//!
//! Host visual verification:
//! - `aginx-term --ppm <out>` (renders terminal + IME without DRM)
//! - `aginx-term --bench-video <mp4> [frames]` (benchmarks H.264 decode + NEON YUV scaler)

mod android_host;
mod apps_host;
mod camera_host;
mod cellular_sms;
mod cellular_voice;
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
mod jianmu_host;
mod jianmu_send;
mod kb;
mod dy_host;
mod gzh_host;
mod mail_host;
mod media_audio;
mod media_demux;
mod media_hls;
mod media_host;
mod media_http;
mod media_player;
mod phone_ui;
mod pinyin;
mod power_host;
mod pty;
mod recorder;
mod research_host;
mod settings_cellular;
mod settings_host;
mod settings_update;
mod settings_wifi;
mod store_host;
mod shop_host;
mod taixu_host;
mod v4l2_dec;
#[allow(dead_code)]
mod web_audio;
mod web_video;
mod term;
mod ui_config;

use drm::Drm;
use eye::{
    ino_drain, ino_init, ino_rearm, pick_wifi_payload, set_eye_affinity, term_eye_respawn,
    term_eye_spawn, term_eye_stop, EyeView, TermEye, TermEyeExit, TEYE_QR_EVERY, TEYE_RETRIES,
    TEYE_STUCK_SECS, TEYE_VIEW_SECS, VOICE_EYE,
};
use gfx::{draw_centered, fill_rect};
use ppm_tool::{host_ppm, ppm_dump};
use tui_render::{term_cell_geom, Render};
use ime_ui::{DictationController, KbInputState, KbTouchAction, KeyboardMode};
use input::InputEvent;
use kb::{Kb, KeyReader, Touch, TouchReader, VolumeKeyReader, KEY_POWER, KEY_VOLUMEDOWN, KEY_VOLUMEUP};
use pty::{
    child_exited, dispatch_diting_ime_event, inject_child, spawn_shell, spawn_shell_in,
    terminate_child_async, tui_toolbar_height, tui_toolbar_hit, TuiToolbarBtn,
};
use recorder::ScreenRecorder;
use std::io::Write as _;
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use term::Term;

static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_exit_signal(_sig: libc::c_int) {
    EXIT_REQUESTED.store(true, Ordering::SeqCst);
}

fn install_exit_signal_handlers() {
    unsafe {
        libc::signal(libc::SIGTERM, handle_exit_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, handle_exit_signal as *const () as libc::sighandler_t);
    }
}

fn write_open_app_atomic(home: &std::path::Path, payload: &str) {
    let dst = home.join("ui/.open_app");
    let tmp = home.join(format!("ui/.open_app.tmp.{}", std::process::id()));
    if std::fs::write(&tmp, payload).is_ok() {
        if std::fs::rename(&tmp, &dst).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

pub(crate) const BG: u32 = 0x0000_0000;
pub(crate) const GREEN: u32 = 0x0034_D399;
pub(crate) const WHITE: u32 = 0x00F5_F7FA;
pub(crate) const ROW_GAP: usize = 8;

// Power management: short press toggles blank; hold >= 1.2s shuts down;
// idle timeout is configurable via `/home/ui/power.toml` (default 90s Desktop / 60s TUI).
const POWER_HOLD: Duration = Duration::from_millis(1200);

/// Transition display blanking atomically: switches DRM DPMS AND notifies the active
/// `diting` web surface (`screen_power`) so CSS animations and UI polling freeze while blanked.
fn set_display_blanked(
    blanked: &mut bool,
    d: &mut Drm,
    diting: &mut diting_host::DitingHost,
    want_blank: bool,
) {
    if *blanked == want_blank {
        return;
    }
    *blanked = want_blank;
    d.dpms(!want_blank);
    diting.set_screen_blanked(want_blank);
}

const VOICE_HOLD: &str = "/run/aginx-voice/hold";
const BOOT_STATE_PATH: &str = "/run/boot.state";
const BIN_AGINX_REBOOT: &str = "/usr/bin/aginx-reboot";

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
    Android(Box<android_host::AndroidSession>),
}

fn power_off(d: &mut Drm, font: &[[u8; 8]; 128], canvas: &mut [u32], blanked: bool) {
    power_off_with_msg(d, font, canvas, blanked, "POWERING OFF");
}

fn power_off_with_msg(
    d: &mut Drm,
    font: &[[u8; 8]; 128],
    canvas: &mut [u32],
    blanked: bool,
    msg: &str,
) {
    let (w, h, pitch) = (d.width as usize, d.height as usize, d.pitch_px());
    fill_rect(canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
    let scale: usize = if msg.len() > 14 { 3 } else { 5 };
    draw_centered(canvas, pitch, w, h, font, (h as i32 - 8 * scale as i32) / 2, msg, scale, GREEN);
    d.back_buf().copy_from_slice(canvas);
    if blanked {
        d.dpms(true);
    } else {
        d.present();
    }
    let _ = std::process::Command::new(BIN_AGINX_REBOOT)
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
            }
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

/// Dismiss an active on-demand `Mode::Eye` QR viewfinder cleanly and return to the
/// originating mini-app or Web Desktop.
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
    }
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
}

// ---------------- main ----------------

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "--wifi-scan" {
        match settings_wifi::settings_wifi_scan(std::path::Path::new(
            settings_wifi::WIFI_CONF_PATH,
        )) {
            Ok(v) => {
                println!("{v}");
                return;
            }
            Err(e) => {
                eprintln!("wifi-scan failed: {e}");
                std::process::exit(1);
            }
        }
    }
    if args.len() > 1 && args[1] == "--cellular-status" {
        println!(
            "{}",
            settings_cellular::cellular_status_json(std::path::Path::new(
                settings_cellular::CELLULAR_CONF_PATH,
            ))
        );
        return;
    }
    if args.len() > 1 && (args[1] == "--cellular-on" || args[1] == "--cellular-off") {
        let on = args[1] == "--cellular-on";
        match settings_cellular::settings_cellular_toggle(
            std::path::Path::new(settings_cellular::CELLULAR_CONF_PATH),
            on,
        ) {
            Ok(v) => {
                println!("{v}");
                return;
            }
            Err(e) => {
                eprintln!("cellular-toggle({on}) failed: {e}");
                std::process::exit(1);
            }
        }
    }
    if args.len() > 1 && args[1] == "--cellular-test" {
        match settings_cellular::settings_cellular_test(std::path::Path::new(
            settings_cellular::CELLULAR_CONF_PATH,
        )) {
            Ok(v) => {
                println!("{v}");
                return;
            }
            Err(e) => {
                eprintln!("cellular-test failed: {e}");
                std::process::exit(1);
            }
        }
    }
    if args.len() > 1 && args[1] == "--sms-list" {
        println!(
            "{}",
            cellular_sms::sms_list_json(std::path::Path::new(cellular_sms::SMS_INBOX_PATH), 30)
        );
        return;
    }
    if args.len() > 3 && args[1] == "--sms-send" {
        match cellular_sms::send_sms(&args[2], &args[3]) {
            Ok(v) => {
                println!("{v}");
                return;
            }
            Err(e) => {
                eprintln!("sms-send failed: {e}");
                std::process::exit(1);
            }
        }
    }
    if args.len() > 1 && args[1] == "--phone-status" {
        println!("{}", cellular_voice::phone_status_json(&phone_ui::resolve_home_dir()));
        return;
    }
    if args.len() > 2 && args[1] == "--phone-dial" {
        let ai_mode = args.get(3).map(|s| s == "--ai").unwrap_or(false);
        match cellular_voice::phone_dial(&phone_ui::resolve_home_dir(), &args[2], ai_mode) {
            Ok(v) => {
                println!("{v}");
                return;
            }
            Err(e) => {
                eprintln!("phone-dial failed: {e}");
                std::process::exit(1);
            }
        }
    }
    if args.len() > 1 && args[1] == "--phone-hangup" {
        let cid = args.get(2).map(String::as_str).unwrap_or("");
        match cellular_voice::phone_hangup(&phone_ui::resolve_home_dir(), cid) {
            Ok(v) => {
                println!("{v}");
                return;
            }
            Err(e) => {
                eprintln!("phone-hangup failed: {e}");
                std::process::exit(1);
            }
        }
    }
    if args.len() > 1 && args[1] == "--phone-recents" {
        println!(
            "{}",
            cellular_voice::phone_recents_json(&phone_ui::resolve_home_dir(), 50)
        );
        return;
    }
    if args.len() > 1 && args[1] == "--wifi-status" {
        println!(
            "{}",
            settings_wifi::wifi_status(std::path::Path::new(settings_wifi::WIFI_CONF_PATH))
        );
        return;
    }
    if args.len() > 1 && (args[1] == "--wifi-on" || args[1] == "--wifi-off") {
        let on = args[1] == "--wifi-on";
        match settings_wifi::settings_wifi_toggle(
            std::path::Path::new(settings_wifi::WIFI_CONF_PATH),
            std::path::Path::new(settings_wifi::WIFI_DISABLED_PATH),
            on,
        ) {
            Ok(v) => {
                println!("{v}");
                return;
            }
            Err(e) => {
                eprintln!("wifi-toggle({on}) failed: {e}");
                std::process::exit(1);
            }
        }
    }
    if args.len() > 1 && args[1] == "--ppm" {
        host_ppm(args.get(2).map(String::as_str).unwrap_or("/tmp/aginx-term.ppm"));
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

    settings_cellular::spawn_boot_autoconnect();
    cellular_sms::spawn_ims_sms_daemon();
    cellular_voice::spawn_voice_watcher(std::path::PathBuf::from("/home"));
    sync_seed_ui_on_boot(
        std::path::Path::new("/home"),
        std::path::Path::new("/usr/share/baize/seed/ui"),
    );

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

    let mut scale = 5usize;
    let tui_bar_h = tui_toolbar_height(w, h);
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

    let mut eye_view = EyeView::default();
    let mut mode = Mode::Desktop;
    let tz = hwd::load_or_exit().tz.clone();
    let mut clock = read_clock(&tz);
    let mut clock_at = Instant::now();
    let mut diting = diting_host::DitingHost::new(diting_host::resolve_diting_socket());
    let mut diting_last_slot_xy: [(usize, usize); 10] = [(0, 0); 10];
    let mut diting_kb_touch = false;
    let mut android_kb_touch = false;
    let mut kb_state = KbInputState::new();
    let mut web_ime_was_active = false;

    let mut eye_for_app_install = false;
    let mut eye_scan_return: Option<(String, String)> = None;
    let mut term_eye: Option<TermEye> = None;
    let mut mode_before_eye: Option<Box<Mode>> = None;
    let mut eye_parked = false;

    let mut talk_holding = false;
    let mut eye_dismiss_swallow = false;

    if let Ok(prog) = std::env::var("AGINX_TERM_START") {
        let prog_str = prog.trim().to_string();
        if !prog_str.is_empty() {
            scale = if prog_str.contains("sh") { 4 } else { 3 };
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
    let mut vol_keys = VolumeKeyReader::discover(pwr.as_ref().map(|p| p.path()));
    let mut last_hw_vol_at: Option<Instant> = None;
    let mut power_cfg = power_host::load_power_settings(&phone_shell.home_dir);
    let mut power_cfg_mtime = power_host::power_config_mtime(&phone_shell.home_dir);
    let mut last_power_cfg_check = Instant::now();
    let mut low_bat_guard = power_host::LowBatteryGuard::new();
    let mut game_perf = power_host::GamePerfGuard::new();
    let mut last_bat_check = Instant::now();
    if power_cfg.typec_prefer_sink {
        let _ = power_host::prefer_typec_sink(std::path::Path::new(power_host::SYS_TYPEC_ROOT));
    }
    if power_cfg_mtime.is_some() {
        let _ = power_host::apply_backlight_pct(
            std::path::Path::new(power_host::SYS_BACKLIGHT_ROOT),
            power_cfg.brightness_pct,
        );
    }
    let mut blanked = false;
    let mut last_input = Instant::now();
    let mut power_down: Option<Instant> = None;

    let mut canvas = vec![0u32; pitch * h];
    {
        let r = Render { font: &font, w, h, pitch };
        let buf = &mut canvas[..];
        match &mode {
            Mode::Desktop => {
                // Deep ocean-midnight boot backdrop matching Home wallpaper until `diting` attaches.
                fill_rect(buf, pitch, w, h, 0, 0, w as i32, h as i32, 0x000A_2138);
            }
            Mode::Eye => r.eye(buf, &eye_view),
            Mode::VideoPlayer(_) | Mode::Android(_) => {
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
    let mut kb_dirty = true;
    let mut held: Option<(InputEvent, Instant)> = None;
    let mut down_y = 0usize;
    let (ino_fd, mut ino_wd) = ino_init();
    let mut recorder = ScreenRecorder::new();
    let mut dmabuf_scanout_live = false;
    install_exit_signal_handlers();

    loop {
        if EXIT_REQUESTED.load(Ordering::Acquire) {
            eprintln!("aginx-term: signal received, shutting down cleanly");
            diting.close();
            if let Mode::VideoPlayer(ref mut vid) = mode {
                vid.release_drm_resources(&mut d);
            }
            drop(mode);
            break;
        }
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
                sess.child.pid = 0;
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

        // 2. Poll input + PTY + camera inotify + diting wakeup pipe + hardware volume keys
        let mut fds = [libc::pollfd {
            fd: -1,
            events: libc::POLLIN,
            revents: 0,
        }; 12];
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
        let vol_idx_start = nfds;
        for vfd in vol_keys.raw_fds() {
            if nfds < fds.len() {
                fds[nfds].fd = vfd;
                nfds += 1;
            }
        }
        let vol_idx_end = nfds;
        let tui_idx = if let Mode::TuiApp(sess) = &mode {
            let idx = nfds;
            fds[nfds].fd = sess.child.master.as_raw_fd();
            nfds += 1;
            Some(idx)
        } else {
            None
        };
        let ino_idx =
            if ino_wd >= 0 && matches!(mode, Mode::Eye | Mode::Desktop | Mode::VideoPlayer(_) | Mode::Android(_)) {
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

        let mut timeout: libc::c_int = if blanked {
            // While OLED is blanked, sleep calmly until power/vol/touch/inotify wakes poll()
            1000
        } else if matches!(mode, Mode::TuiApp(_)) && term.sync_output {
            10
        } else if redraw {
            0
        } else if matches!(mode, Mode::VideoPlayer(_)) {
            // `baize-video` wakes poll() instantly via `vid_wake_idx`; 100ms lets HUD auto-hide tick cleanly.
            100
        } else if matches!(mode, Mode::Android(_)) {
            // Poll shared `fb.bin` `AtomicU64` sequence at ~60Hz for low-latency live Android rendering.
            16
        } else if held.is_some() || power_down.is_some() {
            30
        } else if dictation.is_active() {
            50
        } else if matches!(mode, Mode::Eye) {
            if ino_wd >= 0 {
                200
            } else if term_eye.is_some() {
                12
            } else {
                30
            }
        } else if talk_holding {
            125
        } else if matches!(mode, Mode::Desktop) {
            // Both `diting` (`wake_fd`) and `aginx-voice` (`ino_fd`) wake poll() instantaneously.
            500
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
                        set_display_blanked(&mut blanked, &mut d, &mut diting, false);
                        redraw = true;
                        continue;
                    }
                    match ev {
                        Touch::Down { slot, x, y } => {
                            if slot == 0 {
                                down_y = y;
                                tui_scroll_accum = 0;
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
                                        } else if (slot as usize) < diting_last_slot_xy.len() {
                                            if slot == 0 {
                                                diting_kb_touch = false;
                                            }
                                            diting_last_slot_xy[slot as usize] = (x, y);
                                            diting.handle_touch_slot(slot, "down", x, y, w, h);
                                            redraw = true;
                                        }
                                    } else if slot == 0 && diting.is_fallback_shell() {
                                        match phone_shell.hit_recovery(x, y) {
                                            Some(phone_ui::RecoveryAction::ReloadDesktop) => {
                                                diting.resume_home();
                                                redraw = true;
                                            }
                                            Some(phone_ui::RecoveryAction::OpenTerminal) => {
                                                scale = 4;
                                                kb_visible = true;
                                                kb.set_pinyin(false);
                                                term_cols = cols_for(scale);
                                                let nr = rows_for(true, scale);
                                                term = Term::new(term_cols, nr);
                                                parser = vte::Parser::new();
                                                ime.clear();
                                                dictation.cancel();
                                                if let Ok(child) =
                                                    spawn_shell(term_cols as u16, nr as u16, &["/bin/sh"])
                                                {
                                                    mode = Mode::TuiApp(TuiSession {
                                                        child,
                                                        title: "终端".into(),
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
                                            }
                                            None => {}
                                        }
                                    }
                                }
                                Mode::TuiApp(sess) => {
                                    if slot == 0 && y < tui_bar_h + 24 {
                                        sess.toolbar_touch = true;
                                        match tui_toolbar_hit(x, y, w, h, tui_bar_h) {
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
                                Mode::VideoPlayer(vid) => {
                                    if slot == 0 {
                                        vid.handle_touch_down(x, y);
                                    }
                                }
                                Mode::Android(andr) => {
                                    let kb_mode = andr.ime_kb_mode();
                                    if andr.ime_visible() && y >= kb_mode.top_y(&kg) {
                                        if slot == 0 {
                                            android_kb_touch = true;
                                        }
                                        let actions = kb_state.on_down(
                                            w, &kg, &mut kb, &mut ime, &mut dictation,
                                            kb_mode, slot, x, y,
                                        );
                                        for act in actions {
                                            match act {
                                                KbTouchAction::Commit { text, preedit } => {
                                                    andr.ime_send_commit(&text, &preedit);
                                                }
                                                KbTouchAction::Preedit(pre) => {
                                                    andr.ime_send_composing(&pre);
                                                }
                                                KbTouchAction::Pass { ev, repeatable } => {
                                                    andr.ime_send_key_event(&mut ime, &ev);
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
                                                    ime.clear();
                                                    dictation.cancel();
                                                    andr.ime_send_hide();
                                                }
                                                KbTouchAction::None => {}
                                            }
                                        }
                                        redraw = true;
                                    } else {
                                        if slot == 0 {
                                            android_kb_touch = false;
                                        }
                                        // Finalize any active composing preedit if user taps above
                                        // the keyboard (e.g. WeChat's own green Send button)
                                        if andr.ime_visible() && ime.is_composing() {
                                            ime.clear();
                                            andr.ime_send_commit("", "");
                                            redraw = true;
                                        }
                                        andr.handle_touch_down(slot, x, y, w, h);
                                    }
                                }
                            }
                        }
                        Touch::Move { slot, x, y } => {
                            let mut android_exit = false;
                            match &mut mode {
                                Mode::Desktop
                                    if diting.is_active()
                                        && diting.ime_active()
                                        && (kb_state.is_tracking_slot(slot)
                                            || (slot == 0 && diting_kb_touch)) =>
                                {
                                    let kb_mode = KeyboardMode::Web {
                                        single_line: diting.ime_input_type() != "textarea",
                                        has_text: diting.ime_has_text(),
                                    };
                                    if kb_state.on_move(&kg, &mut kb, kb_mode, slot, x, y) {
                                        kb_dirty = true;
                                        redraw = true;
                                    }
                                }
                                Mode::Desktop
                                    if diting.is_active()
                                        && (slot as usize) < diting_last_slot_xy.len()
                                        && !(slot == 0 && diting_kb_touch)
                                        && !kb_state.is_tracking_slot(slot) =>
                                {
                                    // Forward continuous multi-touch motion directly for every
                                    // active slot (0..10) so left-thumb joystick + right-thumb
                                    // camera/skills run simultaneously with zero focus loss.
                                    let si = slot as usize;
                                    if (x, y) != diting_last_slot_xy[si] {
                                        diting_last_slot_xy[si] = (x, y);
                                        diting.handle_touch_slot(slot, "move", x, y, w, h);
                                    }
                                }
                                Mode::TuiApp(_) if kb_visible => {
                                    if kb_state.on_move(&kg, &mut kb, KeyboardMode::Tui, slot, x, y) {
                                        kb_dirty = true;
                                        redraw = true;
                                    }
                                }
                                Mode::Android(andr) => {
                                    if kb_state.is_tracking_slot(slot)
                                        || (slot == 0 && android_kb_touch)
                                    {
                                        if andr.ime_visible()
                                            && kb_state.on_move(
                                                &kg,
                                                &mut kb,
                                                andr.ime_kb_mode(),
                                                slot,
                                                x,
                                                y,
                                            )
                                        {
                                            kb_dirty = true;
                                            redraw = true;
                                        }
                                    } else if andr.handle_touch_move(slot, x, y, w, h)
                                        == android_host::AndroidTouchAction::ExitToDesktop
                                    {
                                        andr.freeze_in_background();
                                        android_exit = true;
                                    }
                                }
                                _ => {}
                            }
                            if android_exit {
                                kb_state.reset(&mut kb);
                                held = None;
                                android_kb_touch = false;
                                ime.clear();
                                dictation.cancel();
                                mode = Mode::Desktop;
                                diting.resume_home();
                                redraw = true;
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
                                            } else if (slot as usize) < diting_last_slot_xy.len() {
                                                diting_last_slot_xy[slot as usize] = (x, y);
                                                diting.handle_touch_slot(slot, "up", x, y, w, h);
                                                redraw = true;
                                            }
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
                                                    vid.release_drm_resources(&mut d);
                                                    if let Some((pu, eu, et)) = vid.web_track.take() {
                                                        let (pos, dur) = vid.watch_progress();
                                                        web_video::save_watch_progress(
                                                            &phone_shell.home_dir,
                                                            &pu,
                                                            &eu,
                                                            &et,
                                                            pos,
                                                            dur,
                                                        );
                                                    }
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
                                    Mode::Android(andr) => {
                                        if tracked_kb || (slot == 0 && android_kb_touch) {
                                            let (actions, vis) = kb_state.on_up(
                                                &mut kb, &mut ime, &mut dictation, slot,
                                            );
                                            if vis {
                                                kb_dirty = true;
                                            }
                                            for act in actions {
                                                match act {
                                                    KbTouchAction::Commit { text, preedit } => {
                                                        andr.ime_send_commit(&text, &preedit);
                                                    }
                                                    KbTouchAction::Preedit(pre) => {
                                                        andr.ime_send_composing(&pre);
                                                    }
                                                    KbTouchAction::Pass { ev, .. } => {
                                                        andr.ime_send_key_event(&mut ime, &ev);
                                                    }
                                                    KbTouchAction::Dismiss => {
                                                        held = None;
                                                        ime.clear();
                                                        dictation.cancel();
                                                        andr.ime_send_hide();
                                                    }
                                                    KbTouchAction::None => {}
                                                }
                                            }
                                            if slot == 0 {
                                                android_kb_touch = false;
                                            }
                                            redraw = true;
                                        } else if andr.handle_touch_up(slot, x, y, w, h)
                                            == android_host::AndroidTouchAction::ExitToDesktop
                                        {
                                            andr.freeze_in_background();
                                            kb_state.reset(&mut kb);
                                            held = None;
                                            android_kb_touch = false;
                                            ime.clear();
                                            dictation.cancel();
                                            mode = Mode::Desktop;
                                            diting.resume_home();
                                            redraw = true;
                                        }
                                    }
                                }
                            }
                        }
                        Touch::Up { slot, x, y } => {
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
                                            } else if (slot as usize) < diting_last_slot_xy.len() {
                                                let (lx, ly) = diting_last_slot_xy[slot as usize];
                                                diting.handle_touch_slot(slot, "up", lx, ly, w, h);
                                                redraw = true;
                                            }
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
                                    Mode::VideoPlayer(vid) => {
                                        if slot == 0 {
                                            vid.handle_touch_up();
                                        }
                                    }
                                    Mode::Android(andr) => {
                                        if tracked_kb || (slot == 0 && android_kb_touch) {
                                            let (actions, vis) = kb_state.on_up(
                                                &mut kb, &mut ime, &mut dictation, slot,
                                            );
                                            if vis {
                                                kb_dirty = true;
                                            }
                                            for act in actions {
                                                match act {
                                                    KbTouchAction::Commit { text, preedit } => {
                                                        andr.ime_send_commit(&text, &preedit);
                                                    }
                                                    KbTouchAction::Preedit(pre) => {
                                                        andr.ime_send_composing(&pre);
                                                    }
                                                    KbTouchAction::Pass { ev, .. } => {
                                                        andr.ime_send_key_event(&mut ime, &ev);
                                                    }
                                                    KbTouchAction::Dismiss => {
                                                        held = None;
                                                        ime.clear();
                                                        dictation.cancel();
                                                        andr.ime_send_hide();
                                                    }
                                                    KbTouchAction::None => {}
                                                }
                                            }
                                            if slot == 0 {
                                                android_kb_touch = false;
                                            }
                                            redraw = true;
                                        } else if andr.handle_touch_up(slot, x, y, w, h)
                                            == android_host::AndroidTouchAction::ExitToDesktop
                                        {
                                            andr.freeze_in_background();
                                            kb_state.reset(&mut kb);
                                            held = None;
                                            android_kb_touch = false;
                                            ime.clear();
                                            dictation.cancel();
                                            mode = Mode::Desktop;
                                            diting.resume_home();
                                            redraw = true;
                                        }
                                    }
                                }
                            }
                        }
                        Touch::Drag(dy, dx) => {
                            if !kb_state.is_repeating() {
                                held = None;
                            }
                            match &mut mode {
                                Mode::Desktop => {
                                    // Continuous `Touch::Move` already delivers exact pixel coords
                                    // directly to `diting`; avoid duplicate move storms here.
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
                                Mode::VideoPlayer(vid) => {
                                    if vid.handle_touch_drag(dy, dx, w, h) {
                                        redraw = true;
                                    }
                                }
                                Mode::Android(_) => {}
                            }
                        }
                    }
                }
            }
            let mut hw_vol_steps: Vec<i8> = Vec::new();
            if let (Some(idx), Some(p_dev)) = (pwr_idx, pwr.as_mut())
                && fds[idx].revents & libc::POLLIN != 0
            {
                for (code, val) in p_dev.poll() {
                    last_input = Instant::now();
                    if code == KEY_VOLUMEUP && (val == 1 || val == 2) {
                        hw_vol_steps.push(1);
                        continue;
                    }
                    if code == KEY_VOLUMEDOWN && (val == 1 || val == 2) {
                        hw_vol_steps.push(-1);
                        continue;
                    }
                    if code != KEY_POWER {
                        continue;
                    }
                    if val == 1 {
                        power_down = Some(Instant::now());
                    } else if val == 0
                        && let Some(t) = power_down.take()
                        && t.elapsed() < POWER_HOLD
                    {
                        if !blanked && cellular_voice::is_ringing_in() {
                            let _ = cellular_voice::phone_silence_ringtone("");
                            diting.show_toast("来电已静音");
                            redraw = true;
                        } else {
                            let next_blank = !blanked;
                            set_display_blanked(&mut blanked, &mut d, &mut diting, next_blank);
                            if !blanked {
                                redraw = true;
                            }
                        }
                    }
                }
            }
            if (vol_idx_start..vol_idx_end).any(|i| fds[i].revents & libc::POLLIN != 0) {
                hw_vol_steps.extend(vol_keys.poll_steps());
            }
            for step in hw_vol_steps {
                last_input = Instant::now();
                last_hw_vol_at = Some(Instant::now());
                if blanked {
                    set_display_blanked(&mut blanked, &mut d, &mut diting, false);
                }
                if cellular_voice::is_ringing_in() {
                    let _ = cellular_voice::phone_silence_ringtone("");
                    diting.show_toast("来电已静音");
                } else {
                    let vol = media_audio::step_media_vol(step);
                    let pct = media_audio::vol_display_pct(vol);
                    media_audio::bg_audio_set_volume(vol);
                    match &mut mode {
                        Mode::VideoPlayer(vid) => vid.set_volume(vol),
                        _ => diting.show_toast(format!("音量 {pct}%")),
                    }
                }
                redraw = true;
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

        // 3. Power hold shutdown, live `power.toml` reload, idle OLED blanking, & low-battery guard
        if let Some(t) = power_down
            && t.elapsed() >= POWER_HOLD
        {
            power_off(&mut d, &font, &mut canvas, blanked);
        }
        if last_power_cfg_check.elapsed() >= Duration::from_secs(1) {
            last_power_cfg_check = Instant::now();
            let cur_mtime = power_host::power_config_mtime(&phone_shell.home_dir);
            if cur_mtime != power_cfg_mtime {
                power_cfg_mtime = cur_mtime;
                power_cfg = power_host::load_power_settings(&phone_shell.home_dir);
            }
        }
        let keep_screen_awake = match &mode {
            Mode::VideoPlayer(vid) => vid.is_actively_playing(),
            Mode::Eye => true,
            Mode::Android(_) => recorder.is_active() || cellular_voice::is_call_in_progress(),
            Mode::Desktop => {
                diting.is_fullscreen_app()
                    || diting.active_session() == "app-camera"
                    || dictation.is_active()
                    || talk_holding
                    || recorder.is_active()
                    || cellular_voice::is_call_in_progress()
            }
            Mode::TuiApp(_) => {
                dictation.is_active()
                    || talk_holding
                    || recorder.is_active()
                    || cellular_voice::is_call_in_progress()
            }
        };
        if power_host::should_idle_blank(
            blanked,
            last_input.elapsed(),
            matches!(mode, Mode::TuiApp(_)),
            keep_screen_awake,
            power_cfg.idle_blank_secs,
        ) {
            set_display_blanked(&mut blanked, &mut d, &mut diting, true);
        }
        if last_bat_check.elapsed() >= Duration::from_secs(15) {
            last_bat_check = Instant::now();
            let (bat_pct, charging) = power_host::sample_live_battery();
            match low_bat_guard.evaluate(bat_pct, charging, power_cfg.low_battery_guard) {
                power_host::LowBatteryAction::None => {}
                power_host::LowBatteryAction::Warn(pct) => {
                    if !blanked {
                        diting.show_toast(format!("电量不足 {pct}%，请及时充电"));
                        redraw = true;
                    } else {
                        eprintln!("aginx-term: low battery warning ({pct}%, screen blanked)");
                    }
                }
                power_host::LowBatteryAction::Shutdown(pct) => {
                    eprintln!(
                        "aginx-term: critical battery ({pct}% unplugged x2) — graceful poweroff"
                    );
                    if let Mode::VideoPlayer(ref mut vid) = mode {
                        vid.release_drm_resources(&mut d);
                        mode = Mode::Desktop;
                    }
                    if recorder.is_active() {
                        let _ = recorder.stop();
                    }
                    power_off_with_msg(
                        &mut d,
                        &font,
                        &mut canvas,
                        blanked,
                        "LOW BATTERY - POWERING OFF",
                    );
                }
            }
        }

        // 4. Key hold-to-repeat (TUI PTY, Web IME, & Android BaizeIME)
        if let Some((ev, next)) = &mut held
            && Instant::now() >= *next {
                match &mut mode {
                    Mode::Desktop if diting.is_active() && diting.ime_active() => {
                        dispatch_diting_ime_event(&mut diting, &mut ime, ev);
                    }
                    Mode::Android(andr) if andr.ime_visible() => {
                        andr.ime_send_key_event(&mut ime, ev);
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
                Mode::Android(andr) if andr.ime_visible() => {
                    if ime.is_composing() {
                        ime.clear();
                    }
                    andr.ime_send_commit(&text, "");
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

        // 5. On-demand QR camera viewfinder frame polling
        if matches!(mode, Mode::Eye) && eye_view.poll_eye(w as u32, h as u32, term_eye.is_some()) {
            last_input = Instant::now();
            set_display_blanked(&mut blanked, &mut d, &mut diting, false);
            redraw = true;
        }

        // 6. TermEye QR scanner lifecycle (Web Desktop "扫码安装" / 建木 / 邮箱 / 公众号 / Wi-Fi)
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
            match exit {
                TermEyeExit::Hit(payloads) => {
                    if let Some(agent_qr) = payloads
                        .iter()
                        .find(|p| jianmu_host::is_agent_peer_qr(p))
                        .cloned()
                    {
                        let is_merchant_hint = agent_qr.contains("kind=merchant");
                        diting.show_toast(if is_merchant_hint {
                            "正在查验商号名片并接入…"
                        } else {
                            "正在扫码查验并接入…"
                        });
                        let home_clone = phone_shell.home_dir.clone();
                        std::thread::spawn(move || {
                            let toast =
                                match jianmu_host::add_peer_from_qr_live(&home_clone, &agent_qr) {
                                Ok(peer) if peer.kind == "directory" => {
                                    format!("已扫码接入公开黄页「{}」", peer.name)
                                }
                                Ok(peer) if peer.kind == "merchant" => {
                                    if !peer.app_manifest_url.is_empty() {
                                        format!("已扫码接入商号「{}」（可固定桌面应用）", peer.name)
                                    } else {
                                        format!("已扫码接入商号「{}」", peer.name)
                                    }
                                }
                                Ok(peer) => format!("已扫码添加好友「{}」", peer.name),
                                Err(err) => {
                                    eprintln!("aginx-term: qr agent add failed: {err}");
                                    format!("扫码接入失败: {err}")
                                }
                            };
                            let _ = std::fs::write(
                                home_clone.join("ui/.open_app"),
                                serde_json::json!({
                                    "app": "jianmu",
                                    "title": "建木",
                                    "toast": toast
                                })
                                .to_string(),
                            );
                        });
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
                                write_open_app_atomic(
                                    &home_clone,
                                    &serde_json::json!({ "toast": format!("扫码安装失败: {err}") })
                                        .to_string(),
                                );
                            }
                        });
                    } else if let Some(wifi) = pick_wifi_payload(&payloads) {
                        diting.show_toast(format!("正在连接 Wi-Fi「{}」…", wifi.ssid));
                        let home_clone = phone_shell.home_dir.clone();
                        std::thread::spawn(move || {
                            let res = settings_wifi::settings_wifi_connect(
                                std::path::Path::new(settings_wifi::WIFI_CONF_PATH),
                                &wifi.ssid,
                                &wifi.psk,
                                false,
                            );
                            let toast = match res {
                                Ok(_) => format!("已连接并保存 Wi-Fi「{}」", wifi.ssid),
                                Err(e) => format!("连接 Wi-Fi「{}」失败：{e}", wifi.ssid),
                            };
                            write_open_app_atomic(
                                &home_clone,
                                &serde_json::json!({ "toast": toast }).to_string(),
                            );
                        });
                    } else {
                        diting.show_toast("未识别为白泽好友、商号、微应用或 Wi-Fi 二维码");
                    }
                }
                TermEyeExit::GiveUp(msg) => {
                    diting.show_toast(msg);
                }
            }
            if was_app_scan {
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

        // 7. CPU affinity parking while on-demand QR camera streams
        let eye_streaming = term_eye.is_some();
        if eye_streaming != eye_parked {
            eye_parked = eye_streaming;
            set_eye_affinity(eye_parked);
        }

        // 8. Cursor blink, clock, Phone Shell & diting poll
        if last_blink.elapsed() > Duration::from_millis(500) {
            blink_on = !blink_on;
            last_blink = Instant::now();
            if matches!(mode, Mode::TuiApp(_)) && term.view_offset == 0 {
                term.mark_row(term.cursor_y);
            }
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
            set_display_blanked(&mut blanked, &mut d, &mut diting, false);
            redraw = true;
        }
        if let Some(vol) = phone_shell.take_vol_hud() {
            // Skip duplicate `vol.hud` from `aginx-voice` when `aginx-term` just handled the
            // exact same hardware volume key directly (prevents double-stepping on Pixel 5).
            if last_hw_vol_at.is_none_or(|t| t.elapsed() >= Duration::from_millis(500)) {
                last_input = Instant::now();
                set_display_blanked(&mut blanked, &mut d, &mut diting, false);
                if cellular_voice::is_ringing_in() {
                    let _ = cellular_voice::phone_silence_ringtone("");
                    diting.show_toast("来电已静音");
                } else {
                    let clamped = media_audio::persist_media_vol(vol);
                    let pct = media_audio::vol_display_pct(clamped);
                    media_audio::bg_audio_set_volume(clamped);
                    match &mut mode {
                        Mode::VideoPlayer(vid) => vid.set_volume(clamped),
                        _ => diting.show_toast(format!("音量 {pct}%")),
                    }
                }
                redraw = true;
            }
        }
        // Keep OLED awake while ringing or in an active voice call, and pop up the Phone app
        // automatically whenever a new incoming cellular call arrives (even from sleep/other apps).
        if cellular_voice::is_call_in_progress() {
            last_input = Instant::now();
        }
        if let Some(incoming) = cellular_voice::take_incoming_call_alert() {
            last_input = Instant::now();
            set_display_blanked(&mut blanked, &mut d, &mut diting, false);
            match mode {
                Mode::Eye => {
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
                    mode = Mode::Desktop;
                }
                Mode::VideoPlayer(ref mut vid) => {
                    vid.release_drm_resources(&mut d);
                    mode = Mode::Desktop;
                }
                Mode::Android(ref andr) => {
                    andr.freeze_in_background();
                    mode = Mode::Desktop;
                }
                Mode::TuiApp(_) => {
                    mode = Mode::Desktop;
                }
                Mode::Desktop => {}
            }
            let _ = diting.open_app("phone", "电话", &phone_shell.home_dir, w, h, &phone_shell.cfg);
            let who = if incoming.number.trim().is_empty() {
                "未知号码"
            } else {
                incoming.number.trim()
            };
            diting.show_toast(format!("来电：{who}"));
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
                            talk_hold_set();
                            phone_shell.on_voice_hold_start();
                        } else if talk_holding {
                            talk_holding = false;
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
                            d.supports_nv12_overlay(),
                            d.supports_nv12_hw_rotate90(),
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
                    diting_host::HostAction::OpenVideoStream {
                        url,
                        kind,
                        headers,
                        title,
                        return_app,
                        page_url,
                        ep_url,
                        ep_title,
                        resume_ms,
                    } => {
                        diting.close();
                        let web_track = if !page_url.is_empty() {
                            Some((page_url, ep_url, ep_title))
                        } else {
                            None
                        };
                        match media_player::VideoSession::open_stream(
                            url,
                            kind,
                            headers,
                            title,
                            return_app.clone(),
                            web_track,
                            resume_ms,
                            w,
                            h,
                            d.supports_nv12_overlay(),
                            d.supports_nv12_hw_rotate90(),
                        ) {
                            Ok(vid) => {
                                mode = Mode::VideoPlayer(Box::new(vid));
                                redraw = true;
                            }
                            Err(e) => {
                                eprintln!("aginx-term: open video stream failed: {e}");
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
                                diting.show_toast(format!("无法播放在线视频: {e}"));
                                redraw = true;
                            }
                        }
                    }
                    diting_host::HostAction::ScanInstall { return_app } => {
                        if term_eye.is_none() {
                            diting.close();
                            let r = Render { font: &font, w, h, pitch };
                            r.eye(&mut canvas[..], &eye_view);
                            d.back_buf().copy_from_slice(&canvas);
                            d.present();
                            match term_eye_spawn() {
                                Ok(te) => {
                                    term_eye = Some(te);
                                    eye_for_app_install = true;
                                    eye_scan_return = return_app;
                                    mode_before_eye = Some(Box::new(Mode::Desktop));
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
                    diting_host::HostAction::OpenAndroid { package, title } => {
                        diting.close();
                        mode = Mode::Android(Box::new(android_host::AndroidSession::open_app(
                            package, title,
                        )));
                        redraw = true;
                    }
                }
            }
            if let Some(alert) = diting.take_inbound_alert() {
                if blanked {
                    set_display_blanked(&mut blanked, &mut d, &mut diting, false);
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
        } else if let Mode::Android(ref mut andr) = mode {
            let kb_h = KeyboardMode::Web {
                single_line: true,
                has_text: false,
            }
            .total_height(h, &kg);
            let bp = andr.poll_bridge_events(kb_h, h);
            if bp.ime_just_shown || bp.ime_reconfigured {
                kb_state.reset(&mut kb);
                held = None;
                android_kb_touch = false;
                ime.clear();
                kb.set_pinyin(!andr.ime_password() && !andr.ime_number());
                kb.set_page(if andr.ime_number() {
                    kb::Page::Num
                } else {
                    kb::Page::Letters
                });
                redraw = true;
            } else if bp.ime_just_hidden {
                kb_state.reset(&mut kb);
                held = None;
                android_kb_touch = false;
                ime.clear();
                dictation.cancel();
                redraw = true;
            }
            if bp.exit_to_desktop {
                andr.freeze_in_background();
                kb_state.reset(&mut kb);
                held = None;
                android_kb_touch = false;
                ime.clear();
                dictation.cancel();
                mode = Mode::Desktop;
                diting.resume_home();
                redraw = true;
            } else if bp.redraw || andr.poll_new_frame() {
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

        // 8e. On-demand direct control command (`/run/aginx-term.cmd`: `open <app>` | `play <path>` | `rotate` | `seek <ms>` | `vol` | `brightness <pct>` | `wake` | `blank` | `close`)
        if let Ok(raw_cmd) = std::fs::read_to_string("/run/aginx-term.cmd") {
            let _ = std::fs::remove_file("/run/aginx-term.cmd");
            let line = raw_cmd.lines().next().unwrap_or("").trim();
            let mut parts = line.splitn(2, char::is_whitespace);
            let op = parts.next().unwrap_or("");
            let arg = parts.next().unwrap_or("").trim();
            if op != "blank" && blanked {
                set_display_blanked(&mut blanked, &mut d, &mut diting, false);
                last_input = Instant::now();
            }
            match op {
                "open" if !arg.is_empty() => {
                    let is_android_arg = arg == "android" || apps_host::parse_android_app_id(arg).is_some();
                    if let Mode::VideoPlayer(ref mut vid) = mode {
                        vid.release_drm_resources(&mut d);
                        mode = Mode::Desktop;
                    } else if let Mode::Android(ref andr) = mode {
                        if !is_android_arg {
                            andr.freeze_in_background();
                            kb_state.reset(&mut kb);
                            held = None;
                            android_kb_touch = false;
                            ime.clear();
                            dictation.cancel();
                            mode = Mode::Desktop;
                        }
                    }
                    if arg == "android" {
                        if !matches!(mode, Mode::Android(_)) {
                            diting.close();
                            mode = Mode::Android(Box::new(android_host::AndroidSession::open()));
                        }
                    } else if let Some(pkg) = apps_host::parse_android_app_id(arg) {
                        if let Mode::Android(ref mut andr) = mode {
                            andr.launch_package(pkg, None);
                        } else {
                            diting.close();
                            mode = Mode::Android(Box::new(android_host::AndroidSession::open_app(
                                Some(pkg.to_string()),
                                None,
                            )));
                        }
                    } else if arg == "home" {
                        diting.resume_home();
                    } else {
                        let title = match arg {
                            "video" => "视频",
                            "music" => "音乐",
                            "photos" => "相册",
                            "files" => "文件",
                            "settings" => "设置",
                            "jianmu" => "建木",
                            _ => arg,
                        };
                        let _ = diting.open_app(arg, title, &phone_shell.home_dir, w, h, &phone_shell.cfg);
                    }
                    redraw = true;
                }
                "wake" => {
                    last_input = Instant::now();
                    set_display_blanked(&mut blanked, &mut d, &mut diting, false);
                    redraw = true;
                }
                "blank" => {
                    set_display_blanked(&mut blanked, &mut d, &mut diting, true);
                }
                "brightness" => {
                    if let Ok(pct) = arg.parse::<u8>()
                        && let Ok(applied) = power_host::apply_backlight_pct(
                            std::path::Path::new(power_host::SYS_BACKLIGHT_ROOT),
                            pct,
                        )
                    {
                        power_cfg.brightness_pct = applied;
                        let _ = power_host::save_power_settings(&phone_shell.home_dir, &power_cfg);
                        power_cfg_mtime = power_host::power_config_mtime(&phone_shell.home_dir);
                        diting.show_toast(format!("亮度 {applied}%"));
                        redraw = true;
                    }
                }
                "play" if !arg.is_empty() => {
                    last_input = Instant::now();
                    set_display_blanked(&mut blanked, &mut d, &mut diting, false);
                    if let Mode::VideoPlayer(ref mut vid) = mode {
                        vid.release_drm_resources(&mut d);
                        mode = Mode::Desktop;
                    }
                    let p = std::path::PathBuf::from(arg);
                    let title = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "视频".into());
                    match media_player::VideoSession::open(
                        p,
                        title,
                        Some(("video".into(), "视频".into())),
                        w,
                        h,
                        d.supports_nv12_overlay(),
                        d.supports_nv12_hw_rotate90(),
                    ) {
                        Ok(vid) => {
                            mode = Mode::VideoPlayer(Box::new(vid));
                            redraw = true;
                        }
                        Err(e) => eprintln!("aginx-term: cmd play failed: {e}"),
                    }
                }
                "play_url" if !arg.is_empty() => {
                    last_input = Instant::now();
                    set_display_blanked(&mut blanked, &mut d, &mut diting, false);
                    if let Mode::VideoPlayer(ref mut vid) = mode {
                        vid.release_drm_resources(&mut d);
                        mode = Mode::Desktop;
                    }
                    match web_video::resolve_web_page(&phone_shell.home_dir, arg) {
                        Ok(page) => {
                            let first_ep = page.sources.first().and_then(|s| s.episodes.first()).cloned();
                            if let Some(ep) = first_ep {
                                match web_video::resolve_episode_stream(&ep.play_url, &page.page_url) {
                                    Ok(stream) => {
                                        let title = format!("{} · {}", page.title, ep.title);
                                        match media_player::VideoSession::open_stream(
                                            stream.stream_url,
                                            stream.stream_kind,
                                            stream.headers,
                                            title,
                                            Some(("video".into(), "视频".into())),
                                            Some((page.page_url, ep.play_url, ep.title)),
                                            0,
                                            w,
                                            h,
                                            d.supports_nv12_overlay(),
                                            d.supports_nv12_hw_rotate90(),
                                        ) {
                                            Ok(vid) => {
                                                diting.close();
                                                mode = Mode::VideoPlayer(Box::new(vid));
                                                redraw = true;
                                            }
                                            Err(e) => eprintln!("aginx-term: cmd play_url open failed: {e}"),
                                        }
                                    }
                                    Err(e) => eprintln!("aginx-term: cmd play_url sniff failed: {e}"),
                                }
                            }
                        }
                        Err(e) => eprintln!("aginx-term: cmd play_url resolve failed: {e}"),
                    }
                }
                "rotate" => {
                    if let Mode::VideoPlayer(ref mut vid) = mode {
                        vid.toggle_rotate();
                        redraw = true;
                    }
                }
                "seek" => {
                    if let Mode::VideoPlayer(ref mut vid) = mode
                        && let Ok(ms) = arg.parse::<u64>()
                    {
                        vid.seek_to(ms);
                        redraw = true;
                    }
                }
                "vol" => {
                    let vol = if arg == "+" {
                        media_audio::step_media_vol(1)
                    } else if arg == "-" {
                        media_audio::step_media_vol(-1)
                    } else if let Ok(v) = arg.parse::<u8>() {
                        media_audio::persist_media_vol(v)
                    } else {
                        media_audio::current_media_vol()
                    };
                    let pct = media_audio::vol_display_pct(vol);
                    media_audio::bg_audio_set_volume(vol);
                    match &mut mode {
                        Mode::VideoPlayer(vid) => vid.set_volume(vol),
                        _ => diting.show_toast(format!("音量 {pct}%")),
                    }
                    redraw = true;
                }
                "close" => {
                    if let Mode::Android(ref andr) = mode {
                        andr.freeze_in_background();
                        kb_state.reset(&mut kb);
                        held = None;
                        android_kb_touch = false;
                        ime.clear();
                        dictation.cancel();
                        mode = Mode::Desktop;
                        diting.resume_home();
                        redraw = true;
                    } else if let Mode::VideoPlayer(ref mut vid) = mode {
                        vid.release_drm_resources(&mut d);
                        if let Some((pu, eu, et)) = vid.web_track.take() {
                            let (pos, dur) = vid.watch_progress();
                            web_video::save_watch_progress(
                                &phone_shell.home_dir,
                                &pu,
                                &eu,
                                &et,
                                pos,
                                dur,
                            );
                        }
                        let ret = vid.return_app.take();
                        let prev = std::mem::replace(&mut mode, Mode::Desktop);
                        drop(prev);
                        if let Some((aid, atitle)) = ret {
                            let _ = diting.open_app(&aid, &atitle, &phone_shell.home_dir, w, h, &phone_shell.cfg);
                        } else {
                            diting.resume_home();
                        }
                        redraw = true;
                    }
                }
                _ => {}
            }
        }

        let want_game_perf =
            !blanked && matches!(mode, Mode::Desktop) && diting.is_fullscreen_app();
        game_perf.sync(want_game_perf);

        // Sync any newly arrived `SCM_RIGHTS` DMA-BUF fds into DRM (or release stale FBs)
        diting.sync_dmabuf_with_drm(&mut d);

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
            let mut presented_dmabuf = false;
            match &mut mode {
                Mode::Desktop => {
                    if diting.is_active() {
                        if !recorder.is_active() && diting.try_present_dmabuf(&mut d) {
                            presented_dmabuf = true;
                        } else {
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
                            // Direct-to-DRM-backbuffer compositing eliminates a full ~10MB
                            // `canvas -> d.back_buf()` CPU memcpy on every 60fps micro-app frame.
                            let target_buf: &mut [u32] = if !recorder.is_active() {
                                direct = true;
                                d.back_buf()
                            } else {
                                buf
                            };
                            diting.composite_clipped(
                                target_buf,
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
                                    target_buf,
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
                        }
                    } else if diting.is_fallback_shell() {
                        phone_shell.render_recovery(buf, pitch, w, h, &font, &clock.time);
                    } else {
                        fill_rect(buf, pitch, w, h, 0, 0, w as i32, h as i32, 0x000A_2138);
                    }
                }
                Mode::VideoPlayer(vid) => {
                    if vid.present(&mut d, w, h, &font, recorder.is_active()) {
                        presented_dmabuf = true;
                    } else {
                        direct = true;
                    }
                }
                Mode::Android(andr) => {
                    let target_buf: &mut [u32] = if !recorder.is_active() {
                        direct = true;
                        d.back_buf()
                    } else {
                        buf
                    };
                    andr.blit_to_drm(target_buf, pitch, w, h, &font);
                    if andr.ime_visible() {
                        let kb_mode = andr.ime_kb_mode();
                        let dark_kb = andr.sample_surface_is_dark(kb_mode.top_y(&kg), h);
                        ime_ui::paint_keyboard_themed(
                            target_buf,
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
                            Some(dark_kb),
                        );
                    }
                }
                Mode::Eye => {
                    direct = eye_view.blit_eye_raw(d.back_buf(), pitch, w, h);
                    if !direct {
                        r.eye(buf, &eye_view);
                    }
                    let label = "对准二维码 · 轻触退出";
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
            dmabuf_scanout_live = presented_dmabuf;
            if !presented_dmabuf {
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
        }

        // 10. On-demand live framebuffer screenshot dump & async screen recorder
        if std::path::Path::new("/run/aginx-term.dump").exists() {
            let _ = std::fs::remove_file("/run/aginx-term.dump");
            let mut dumped_canvas = false;
            if let Mode::VideoPlayer(ref mut vid) = mode {
                if vid.is_zero_copy_live()
                    && vid.dump_snapshot_to(&mut canvas, pitch, w, h, &font)
                {
                    dumped_canvas = true;
                }
            } else if dmabuf_scanout_live {
                let _ = diting.copy_active_dmabuf_to(&mut canvas, pitch, w, h);
                dumped_canvas = true;
            }
            let dump_src: &[u32] = if dumped_canvas {
                &canvas
            } else if matches!(mode, Mode::VideoPlayer(_) | Mode::Eye | Mode::Android(_))
                || (matches!(mode, Mode::Desktop) && diting.is_active() && !recorder.is_active())
            {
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

/// Ensure every built-in first-party system web app shipped under `/usr/share/baize/seed/ui/apps/`
/// exists in `/home/ui/apps/<id>/` on boot (critical when an older `aginx-term` performed an OTA
/// that extracted newly added system apps like `video`/`music` into `seed/` before restarting into
/// this newer binary), and refresh the stock Home desktop template when untouched by the user.
/// Never overwrites user-customized files or touches user data.
fn sync_seed_app_tree(src_dir: &std::path::Path, dst_dir: &std::path::Path, depth: u8) {
    if depth > 3 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(src_dir) else {
        return;
    };
    for ent in rd.flatten() {
        let name = ent.file_name();
        let s = name.to_string_lossy();
        if s.is_empty() || s.starts_with('.') {
            continue;
        }
        let sp = ent.path();
        let dp = dst_dir.join(&name);
        if sp.is_dir() {
            let _ = std::fs::create_dir_all(&dp);
            sync_seed_app_tree(&sp, &dp, depth + 1);
        } else if sp.is_file() && !dp.exists() {
            if let Some(parent) = dp.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::copy(&sp, &dp);
        }
    }
}

fn sync_seed_ui_on_boot(home_dir: &std::path::Path, seed_ui_dir: &std::path::Path) {
    let seed_apps = seed_ui_dir.join("apps");
    if let Ok(rd) = std::fs::read_dir(&seed_apps) {
        for ent in rd.flatten() {
            let src_dir = ent.path();
            if !src_dir.is_dir() {
                continue;
            }
            let Some(app_id) = ent.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if !baize_common::is_valid_app_id(&app_id) || !src_dir.join("index.html").is_file() {
                continue;
            }
            let dst_dir = home_dir.join("ui/apps").join(&app_id);
            if std::fs::create_dir_all(&dst_dir).is_err() {
                continue;
            }
            sync_seed_app_tree(&src_dir, &dst_dir, 0);
        }
    }

    // Refresh stock Home screen template (adds new first-party icon SVGs like video/music)
    // ONLY when absent or still the untouched stock `<title>baize · 白泽桌面</title>` template.
    let seed_home = seed_ui_dir.join("home/index.html");
    if let Ok(seed_bytes) = std::fs::read(&seed_home) {
        let dst_home = home_dir.join("ui/home/index.html");
        let cur = std::fs::read(&dst_home).ok();
        let should_update = match cur {
            None => true,
            Some(ref cur_bytes) => {
                cur_bytes != &seed_bytes
                    && String::from_utf8_lossy(cur_bytes).contains("<title>baize · 白泽桌面</title>")
            }
        };
        if should_update {
            if let Some(parent) = dst_home.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let tmp = dst_home.with_extension("html.tmp");
            if std::fs::write(&tmp, &seed_bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &dst_home);
            }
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

    #[test]
    fn sync_seed_ui_on_boot_installs_new_builtin_apps_and_preserves_custom_files() {
        let root = std::env::temp_dir().join(format!("baize-boot-seed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let seed_ui = root.join("seed/ui");
        let home = root.join("home");

        // Seed contains new built-in apps (video, music) + updated stock home template
        for (id, html) in [
            ("video", "<html><title>视频</title></html>"),
            ("music", "<html><title>音乐</title></html>"),
            ("photos", "<html><title>新版相册</title></html>"),
        ] {
            let d = seed_ui.join("apps").join(id);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("index.html"), html).unwrap();
            std::fs::write(d.join("app.json"), format!(r#"{{"name":"{id}"}}"#)).unwrap();
        }
        std::fs::create_dir_all(seed_ui.join("home")).unwrap();
        std::fs::write(
            seed_ui.join("home/index.html"),
            "<html><title>baize · 白泽桌面</title><!-- v0.1.9 video+music icons --></html>",
        )
        .unwrap();

        // Simulate a v0.1.7 phone: has existing photos + old stock home, lacks video & music
        std::fs::create_dir_all(home.join("ui/apps/photos")).unwrap();
        std::fs::write(home.join("ui/apps/photos/index.html"), "USER_CUSTOM_PHOTOS").unwrap();
        std::fs::create_dir_all(home.join("ui/home")).unwrap();
        std::fs::write(
            home.join("ui/home/index.html"),
            "<html><title>baize · 白泽桌面</title><!-- old v0.1.7 --></html>",
        )
        .unwrap();

        sync_seed_ui_on_boot(&home, &seed_ui);

        // Positive: newly added video & music are auto-installed, stock home refreshed
        assert!(home.join("ui/apps/video/index.html").is_file());
        assert!(home.join("ui/apps/video/app.json").is_file());
        assert!(home.join("ui/apps/music/index.html").is_file());
        assert!(home.join("ui/apps/music/app.json").is_file());
        assert!(
            std::fs::read_to_string(home.join("ui/home/index.html"))
                .unwrap()
                .contains("v0.1.9")
        );
        // Existing app index.html is never clobbered on boot
        assert_eq!(
            std::fs::read_to_string(home.join("ui/apps/photos/index.html")).unwrap(),
            "USER_CUSTOM_PHOTOS"
        );

        // Negative: user-customized home screen (different <title>) MUST NEVER be overwritten
        std::fs::write(
            home.join("ui/home/index.html"),
            "<html><title>我的自定义桌面</title></html>",
        )
        .unwrap();
        sync_seed_ui_on_boot(&home, &seed_ui);
        assert_eq!(
            std::fs::read_to_string(home.join("ui/home/index.html")).unwrap(),
            "<html><title>我的自定义桌面</title></html>"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
