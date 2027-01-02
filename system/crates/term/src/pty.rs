//! PTY lifecycle, TUI top-bar hit geometry, proxy auto-injection, and unified keyboard dispatch.
//!
//! Extracted from `main.rs` so native CLI/TUI sessions (`Claude Code`, `Grok`, `Codex`, `终端`)
//! and `diting` Web IME routing live in one self-contained, unit-tested module.

use std::io::Write as _;
use std::os::unix::io::{AsRawFd, FromRawFd};
use std::time::Duration;

use baize_common::{
    DEFAULT_NO_PROXY, DEFAULT_SOCKS_PROXY_ADDR, DEFAULT_SOCKS_PROXY_URL, local_socks_proxy_open,
};

use crate::chrome;
use crate::diting_host;
use crate::input::{self, Dir, InputEvent, KeyEvent};
use crate::pinyin;
use crate::term::Term;

pub struct Child {
    pub master: std::fs::File,
    pub pid: libc::pid_t,
}

impl Drop for Child {
    fn drop(&mut self) {
        if self.pid > 0 {
            let pid = self.pid;
            self.pid = 0;
            terminate_pid_async(pid);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TuiToolbarBtn {
    Back,
    ToggleKb,
}

/// Top bar height for native TUI mini-programs (`Claude Code`, `Grok`, `Codex`, `终端`).
/// Matches the WeChat mini-program header height cleanly across all panel resolutions & cutouts.
pub fn tui_toolbar_height(screen_w: usize, screen_h: usize) -> usize {
    chrome::top_bar_height(screen_w, screen_h)
}

/// Hit zones for the unified WeChat-style TUI top bar:
/// - Left safe-area `键盘` pill -> `ToggleKb`
/// - Right capsule `• ● •` half -> `ToggleKb`
/// - Right capsule `◉` close half -> `Back` (close TUI back to Desktop)
pub fn tui_toolbar_hit(
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    strip_h: usize,
) -> Option<TuiToolbarBtn> {
    if y >= strip_h + 24 {
        return None;
    }
    let sf = chrome::ui_scale(w, h);
    let cap_w = (chrome::MINI_CAPSULE_BASE_W * sf).round() as usize;
    let right_pad = (chrome::MINI_CAPSULE_RIGHT_PAD * sf).round() as usize;
    let cap_x = w.saturating_sub(right_pad + cap_w);
    let cap_mid = cap_x + cap_w / 2;
    if x >= cap_mid.saturating_sub(4) {
        return Some(TuiToolbarBtn::Back);
    }
    if x >= cap_x.saturating_sub(20) {
        return Some(TuiToolbarBtn::ToggleKb);
    }
    let left_x = chrome::left_safe_x(sf);
    let kb_w = (188.0 * sf).round() as usize;
    if x >= left_x.saturating_sub(20) && x <= left_x + kb_w + 20 {
        return Some(TuiToolbarBtn::ToggleKb);
    }
    None
}

/// Compute default proxy env vars for native TUI children (e.g. Grok / Codex / git) when
/// local `aginx-proxy` (`127.0.0.1:8800`) is listening and no explicit proxy is already set.
/// Keeps domestic/local endpoints (`127.0.0.1`, `brain.aginx.net`, `*.cn`) direct via `NO_PROXY`.
pub fn default_tui_proxy_env(proxy_open: bool, already_has_proxy: bool) -> Vec<(String, String)> {
    if !proxy_open || already_has_proxy {
        return Vec::new();
    }
    vec![
        ("HTTPS_PROXY".into(), DEFAULT_SOCKS_PROXY_URL.into()),
        ("HTTP_PROXY".into(), DEFAULT_SOCKS_PROXY_URL.into()),
        ("ALL_PROXY".into(), DEFAULT_SOCKS_PROXY_URL.into()),
        ("https_proxy".into(), DEFAULT_SOCKS_PROXY_URL.into()),
        ("http_proxy".into(), DEFAULT_SOCKS_PROXY_URL.into()),
        ("all_proxy".into(), DEFAULT_SOCKS_PROXY_URL.into()),
        ("NO_PROXY".into(), DEFAULT_NO_PROXY.into()),
        ("no_proxy".into(), DEFAULT_NO_PROXY.into()),
    ]
}

pub fn spawn_shell(cols: u16, rows: u16, argv: &[&str]) -> Result<Child, String> {
    spawn_shell_in(cols, rows, argv, None, &[])
}

pub fn spawn_shell_in(
    cols: u16,
    rows: u16,
    argv: &[&str],
    cwd: Option<&str>,
    extra_env: &[(String, String)],
) -> Result<Child, String> {
    if argv.is_empty() {
        return Err("empty argv".into());
    }
    let has_explicit_proxy = ["HTTPS_PROXY", "ALL_PROXY", "https_proxy", "all_proxy"]
        .iter()
        .any(|k| {
            extra_env
                .iter()
                .any(|(ek, ev)| ek == k && !ev.trim().is_empty())
        });
    // Pre-allocate ALL strings (`prog`, `argv`, `cwd`, `envp`) BEFORE `fork()` so the child
    // calls strictly async-signal-safe syscalls only (zero post-fork heap allocation or `setenv`
    // deadlock in a multi-threaded parent).
    let unset_proxy: std::collections::HashSet<&str> = if has_explicit_proxy {
        std::collections::HashSet::new()
    } else {
        [
            "BAIZE_PROXY_URL",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
        ]
        .into_iter()
        .filter(|k| {
            std::env::var(k)
                .ok()
                .is_some_and(|v| baize_common::should_bypass_lan_proxy(&v))
        })
        .collect()
    };
    let mut env_map: std::collections::BTreeMap<String, String> = std::env::vars()
        .filter(|(k, _)| !unset_proxy.contains(k.as_str()))
        .collect();
    env_map.insert("TERM".into(), "xterm-256color".into());
    env_map.insert("COLORTERM".into(), "truecolor".into());
    env_map.insert("HOME".into(), "/home".into());
    env_map.insert(
        "PATH".into(),
        "/home/apps/bin:/var/bin:/usr/bin:/bin".into(),
    );
    let mut child_env = if has_explicit_proxy {
        Vec::new()
    } else if let Some(saved_proxy) = crate::settings_host::configured_tui_proxy_env() {
        saved_proxy
    } else {
        let env_has_proxy = ["HTTPS_PROXY", "ALL_PROXY", "https_proxy", "all_proxy"]
            .iter()
            .any(|k| {
                std::env::var(k).ok().is_some_and(|v| {
                    !v.trim().is_empty() && !baize_common::should_bypass_lan_proxy(&v)
                })
            });
        default_tui_proxy_env(local_socks_proxy_open(DEFAULT_SOCKS_PROXY_ADDR), env_has_proxy)
    };
    child_env.extend(extra_env.iter().cloned());
    for (k, v) in child_env {
        env_map.insert(k, v);
    }
    let env_owned: Vec<std::ffi::CString> = env_map
        .into_iter()
        .filter_map(|(k, v)| std::ffi::CString::new(format!("{k}={v}")).ok())
        .collect();
    let mut cenvp: Vec<*const libc::c_char> = env_owned.iter().map(|c| c.as_ptr()).collect();
    cenvp.push(std::ptr::null());

    let cdir = std::ffi::CString::new(cwd.unwrap_or("/home"))
        .map_err(|_| "invalid cwd containing NUL".to_string())?;
    let prog = std::ffi::CString::new(argv[0])
        .map_err(|_| "invalid program name containing NUL".to_string())?;
    let mut argv_owned: Vec<std::ffi::CString> = Vec::with_capacity(argv.len());
    for a in argv {
        argv_owned.push(
            std::ffi::CString::new(*a)
                .map_err(|_| "invalid argument containing NUL".to_string())?,
        );
    }
    let mut cargv: Vec<*const libc::c_char> = argv_owned.iter().map(|c| c.as_ptr()).collect();
    cargv.push(std::ptr::null());

    let mut master: libc::c_int = -1;
    let mut slave: libc::c_int = -1;
    let mut ws = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let rc = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut ws,
        )
    };
    if rc != 0 {
        return Err(format!("openpty: {}", std::io::Error::last_os_error()));
    }
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        unsafe {
            libc::close(master);
            libc::close(slave);
        }
        return Err("fork failed".into());
    }
    if pid == 0 {
        unsafe {
            libc::setsid();
            libc::ioctl(slave, libc::TIOCSCTTY as _, 0);
            libc::dup2(slave, 0);
            libc::dup2(slave, 1);
            libc::dup2(slave, 2);
            libc::close(master);
            if slave > 2 {
                libc::close(slave);
            }
            for sig in [
                libc::SIGHUP,
                libc::SIGINT,
                libc::SIGQUIT,
                libc::SIGTERM,
                libc::SIGTSTP,
                libc::SIGTTIN,
                libc::SIGTTOU,
                libc::SIGPIPE,
            ] {
                libc::signal(sig, libc::SIG_DFL);
            }
            let empty: libc::sigset_t = std::mem::zeroed();
            libc::sigprocmask(libc::SIG_SETMASK, &empty, std::ptr::null_mut());
            if libc::chdir(cdir.as_ptr()) != 0 {
                let _ = libc::chdir(c"/home".as_ptr());
            }
            libc::execve(prog.as_ptr(), cargv.as_ptr(), cenvp.as_ptr());
            let msg = b"aginx-term: exec failed\r\n";
            libc::write(1, msg.as_ptr() as *const _, msg.len());
            libc::_exit(127);
        }
    }
    unsafe {
        libc::close(slave);
        let flags = libc::fcntl(master, libc::F_GETFL);
        libc::fcntl(master, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
    Ok(Child {
        master: unsafe { std::fs::File::from_raw_fd(master) },
        pid,
    })
}

/// Immediately release the PTY master (sending SIGHUP to the foreground pgrp) and
/// reap the child asynchronously so `< 返回` returns to Web Desktop with 0ms latency
/// and zero zombie processes even if a TUI traps SIGHUP.
pub fn terminate_child_async(mut child: Child) {
    let pid = child.pid;
    child.pid = 0;
    drop(child);
    if pid > 0 {
        terminate_pid_async(pid);
    }
}

fn terminate_pid_async(pid: libc::pid_t) {
    unsafe {
        libc::kill(pid, libc::SIGHUP);
        libc::kill(pid, libc::SIGTERM);
    }
    std::thread::spawn(move || {
        for _ in 0..30 {
            if child_exited(pid) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        unsafe {
            libc::kill(pid, libc::SIGKILL);
            let mut status: libc::c_int = 0;
            libc::waitpid(pid, &mut status, 0);
        }
    });
}

pub fn child_exited(pid: libc::pid_t) -> bool {
    let mut status: libc::c_int = 0;
    let r = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
    r == pid
}

/// Write a keyboard/IME `InputEvent` to the active PTY child and pull echo into the same frame.
pub fn inject_child(
    child: &mut Child,
    term: &mut Term,
    parser: &mut vte::Parser,
    ev: &InputEvent,
) {
    let bytes = input::encode(ev, term.app_cursor);
    if std::env::var("AGINX_TERM_DEBUG").is_ok() {
        eprintln!(
            "aginx-term: inject {:?} appcur={} -> {} bytes {:?}",
            ev,
            term.app_cursor,
            bytes.len(),
            String::from_utf8_lossy(&bytes)
        );
    }
    if bytes.is_empty() {
        return;
    }
    let _ = child.master.write_all(&bytes);
    let mut pfd = libc::pollfd {
        fd: child.master.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    if unsafe { libc::poll(&mut pfd, 1, 15) } > 0 {
        let mut buf2 = [0u8; 8192];
        if let Ok(n) = std::io::Read::read(&mut child.master, &mut buf2) {
            for &b in &buf2[..n] {
                parser.advance(term, b);
            }
            term.jump_live();
        }
    }
}

/// Route an `InputEvent` from the Unified System Keyboard into a focused `diting` Web `<input>`/`<textarea>`.
pub fn dispatch_diting_ime_event(
    diting: &mut diting_host::DitingHost,
    ime: &mut pinyin::Ime,
    ev: &InputEvent,
) {
    match ev {
        InputEvent::Text(s) => {
            if !s.is_empty() {
                diting.send_text_input(s, false);
            }
        }
        InputEvent::Key(KeyEvent::Backspace) => diting.send_key("Backspace"),
        InputEvent::Key(KeyEvent::Enter) => {
            if diting.ime_input_type() == "textarea" {
                diting.send_key("Enter");
            } else {
                diting.send_text_input("", true);
                ime.clear();
                diting.clear_ime();
            }
        }
        InputEvent::Key(KeyEvent::Esc) => {
            ime.clear();
            diting.clear_ime();
        }
        InputEvent::Key(KeyEvent::Tab) => diting.send_key("Tab"),
        InputEvent::Key(KeyEvent::Arrow(Dir::Left)) => diting.send_key("ArrowLeft"),
        InputEvent::Key(KeyEvent::Arrow(Dir::Right)) => diting.send_key("ArrowRight"),
        InputEvent::Key(KeyEvent::Arrow(Dir::Up)) => diting.send_key("ArrowUp"),
        InputEvent::Key(KeyEvent::Arrow(Dir::Down)) => diting.send_key("ArrowDown"),
        InputEvent::Key(KeyEvent::Ctrl(_)) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tui_proxy_env_positive_and_negative() {
        let env = default_tui_proxy_env(true, false);
        assert!(env
            .iter()
            .any(|(k, v)| k == "HTTPS_PROXY" && v == DEFAULT_SOCKS_PROXY_URL));
        assert!(env
            .iter()
            .any(|(k, v)| k == "ALL_PROXY" && v == DEFAULT_SOCKS_PROXY_URL));
        assert!(env
            .iter()
            .any(|(k, v)| k == "NO_PROXY" && v.contains("brain.aginx.net") && v.contains("127.0.0.1")));

        assert!(default_tui_proxy_env(false, false).is_empty());
        assert!(default_tui_proxy_env(true, true).is_empty());
    }

    #[test]
    fn tui_toolbar_hit_clears_bezel_and_matches_wechat_capsule() {
        let (w, h) = (1080usize, 2340usize); // D14-exempt: fixture panel geometry
        let bar_h = tui_toolbar_height(w, h);
        assert!((120..=134).contains(&bar_h), "bar_h={bar_h}");
        // Right capsule `◉` closes TUI mini-program
        assert_eq!(tui_toolbar_hit(1000, 80, w, h, bar_h), Some(TuiToolbarBtn::Back));
        // Right capsule `• ● •` and left safe-area `键盘` pill toggle keyboard
        assert_eq!(tui_toolbar_hit(880, 80, w, h, bar_h), Some(TuiToolbarBtn::ToggleKb));
        let left_hit_x = chrome::left_safe_x(chrome::ui_scale(w, h)) + 60;
        assert_eq!(tui_toolbar_hit(left_hit_x, 80, w, h, bar_h), Some(TuiToolbarBtn::ToggleKb));
        // Negative: center title and below-toolbar y must NOT trigger
        assert_eq!(tui_toolbar_hit(540, 80, w, h, bar_h), None);
        assert_eq!(tui_toolbar_hit(1000, bar_h + 30, w, h, bar_h), None);
        assert_eq!(tui_toolbar_hit(left_hit_x, bar_h + 30, w, h, bar_h), None);
    }
}
