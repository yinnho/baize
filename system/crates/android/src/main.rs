//! `aginx-android` — Lightweight pure-Rust Android Container Runtime for Baize (M1).
//!
//! Subcommands:
//!   check                          Probe kernel PID_NS/IPC_NS/binderfs/overlayfs readiness (JSON)
//!   init --system <img1> --vendor <img2> [--symlink]
//!                                  Validate ext4 images and stage into container store
//!   start [--wayland] [--no-net]   Boot isolated Android container (`init` as PID 1 + private binderfs)
//!   stop                           Gracefully stop container, unmount overlay/loop, teardown veth
//!   status                         Report running/frozen/stopped state, PID, memory, ADB endpoint
//!   freeze | thaw                  Zero-power cgroup v2 freeze / instant resume
//!   exec <cmd...>                  Execute a command inside the running container namespaces (`setns`)

mod apps;
mod audio_bridge;
mod images;
mod netlink;
mod preflight;
mod runtime;
mod setup;
mod wayland_stub;
mod wechat;

use std::path::PathBuf;

use anyhow::{anyhow, Result};
use serde_json::json;

use images::ContainerConfig;

fn flag_val(args: &[String], flag: &str) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == flag {
            return it.next().cloned();
        }
    }
    None
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("");
    let mut cfg = ContainerConfig::default();
    if let Some(s) = flag_val(&args, "--state-dir") {
        cfg.state_dir = PathBuf::from(s);
    }
    if let Some(d) = flag_val(&args, "--data-dir") {
        cfg.data_dir = PathBuf::from(d);
    }

    match cmd {
        "check" => {
            let rep = preflight::run_preflight(&cfg.state_dir, &cfg.data_dir);
            println!("{}", serde_json::to_string_pretty(&rep)?);
            if !rep.ready {
                std::process::exit(3);
            }
            Ok(())
        }
        "init" => {
            let sys = flag_val(&args, "--system")
                .ok_or_else(|| anyhow!("usage: aginx-android init --system <system.img> --vendor <vendor.img> [--symlink]"))?;
            let ven = flag_val(&args, "--vendor")
                .ok_or_else(|| anyhow!("usage: aginx-android init --system <system.img> --vendor <vendor.img> [--symlink]"))?;
            let symlink = args.iter().any(|a| a == "--symlink");
            let (sl, vl) = images::init_images(&cfg, &PathBuf::from(&sys), &PathBuf::from(&ven), symlink)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "ok": true,
                    "system_bytes": sl,
                    "vendor_bytes": vl,
                    "state_dir": cfg.state_dir,
                    "data_dir": cfg.data_dir,
                }))?
            );
            Ok(())
        }
        "start" => {
            if args.iter().any(|a| a == "--wayland") {
                cfg.headless = false;
            }
            if args.iter().any(|a| a == "--hw-gpu") {
                cfg.hw_gpu = true;
            }
            if args.iter().any(|a| a == "--sw-gpu") {
                cfg.hw_gpu = false;
            }
            if args.iter().any(|a| a == "--no-net") {
                cfg.enable_network = false;
            }
            let st = runtime::start(&cfg)?;
            println!("{}", serde_json::to_string_pretty(&st)?);
            Ok(())
        }
        "stop" => {
            let st = runtime::stop(&cfg)?;
            println!("{}", serde_json::to_string_pretty(&st)?);
            Ok(())
        }
        "status" => {
            let st = runtime::status(&cfg);
            println!("{}", serde_json::to_string_pretty(&st)?);
            Ok(())
        }
        "freeze" => {
            let st = runtime::freeze(&cfg, true)?;
            println!("{}", serde_json::to_string_pretty(&st)?);
            Ok(())
        }
        "thaw" => {
            let st = runtime::freeze(&cfg, false)?;
            println!("{}", serde_json::to_string_pretty(&st)?);
            Ok(())
        }
        "install" => {
            let apk = args
                .get(1)
                .ok_or_else(|| anyhow!("usage: aginx-android install <path/to/app.apk>"))?;
            let src = PathBuf::from(apk);
            if !src.is_file() {
                anyhow::bail!("APK not found: {}", src.display());
            }
            // Write into the live mounted container `/data/local/tmp/` (backed by userdata.img)
            // using O_NOFOLLOW | O_CREAT | O_EXCL so a container-planted symlink can never hijack a host file.
            let mounted_tmp = cfg.state_dir.join("runtime/rootfs/data/local/tmp");
            let tmp_dir = if mounted_tmp.is_dir() {
                mounted_tmp
            } else {
                cfg.data_dir.join("local/tmp")
            };
            std::fs::create_dir_all(&tmp_dir)?;
            let ts_ns = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let fname = format!("baize-install-{}-{ts_ns}.apk", std::process::id());
            let dst = tmp_dir.join(&fname);
            {
                use std::os::unix::fs::OpenOptionsExt;
                let mut reader = std::fs::File::open(&src)?;
                let mut opts = std::fs::OpenOptions::new();
                opts.write(true).create_new(true).mode(0o644);
                #[cfg(target_os = "linux")]
                opts.custom_flags(libc::O_NOFOLLOW);
                let mut writer = opts.open(&dst)?;
                std::io::copy(&mut reader, &mut writer)?;
                let _ = writer.sync_all();
            }
            let container_apk = format!("/data/local/tmp/{fname}");
            let code = runtime::exec_in_container(
                &cfg,
                &[
                    "/system/bin/pm".into(),
                    "install".into(),
                    "-r".into(),
                    "-g".into(),
                    container_apk,
                ],
            )?;
            let _ = std::fs::remove_file(&dst);
            if code == 0 {
                let _ = apps::sync_installed_apps(&cfg);
            }
            std::process::exit(code);
        }
        "sync-apps" => {
            let entries = apps::sync_installed_apps(&cfg)?;
            println!("{}", serde_json::to_string_pretty(&entries)?);
            Ok(())
        }
        "capsule-setup" => {
            let rep = runtime::setup_capsule(&cfg)?;
            println!("{}", serde_json::to_string_pretty(&rep)?);
            if !rep.ok {
                std::process::exit(1);
            }
            Ok(())
        }
        "launch" => {
            let pkg = args
                .get(1)
                .ok_or_else(|| anyhow!("usage: aginx-android launch <package> [activity]"))?;
            let act = args.get(2).map(|s| s.as_str());
            let launched = apps::launch_package(&cfg, pkg, act)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "ok": true,
                    "package": pkg,
                    "launched": launched,
                }))?
            );
            Ok(())
        }
        "setup-runtime" => {
            let mut opts = setup::SetupRuntimeOpts::default();
            opts.custom_url = flag_val(&args, "--url");
            opts.custom_sha256 = flag_val(&args, "--sha256");
            opts.no_start = args.iter().any(|a| a == "--no-start");
            if args.iter().any(|a| a == "--no-keep-alive") {
                opts.keep_alive = false;
            }
            if let Some(p) = flag_val(&args, "--progress-file") {
                opts.progress_path = PathBuf::from(p);
            }
            let res = setup::setup_runtime(&cfg, &opts)?;
            println!("{}", serde_json::to_string_pretty(&res)?);
            Ok(())
        }
        "uninstall-runtime" => {
            let purge_data = args.iter().any(|a| a == "--purge-data");
            let res = setup::uninstall_runtime(&cfg, purge_data)?;
            println!("{}", serde_json::to_string_pretty(&res)?);
            Ok(())
        }
        "uninstall" => {
            let pkg = args
                .get(1)
                .ok_or_else(|| anyhow!("usage: aginx-android uninstall <package>"))?;
            let entries = apps::uninstall_package(&cfg, pkg)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "ok": true,
                    "uninstalled": pkg,
                    "remaining": entries.len(),
                }))?
            );
            Ok(())
        }
        "wechat" => {
            let sub = args.get(1).map(|s| s.as_str()).unwrap_or("status");
            let force = args.iter().any(|a| a == "--force");
            match sub {
                "enable-mode-a" => {
                    let st = wechat::enable_mode_a(&cfg)?;
                    println!("{}", serde_json::to_string_pretty(&st)?);
                    Ok(())
                }
                "status" => {
                    let st = wechat::wechat_status(&cfg);
                    println!("{}", serde_json::to_string_pretty(&st)?);
                    Ok(())
                }
                "contacts" => {
                    let list = wechat::load_contacts_from(std::path::Path::new(
                        wechat::CONTACTS_FILE,
                    ));
                    println!("{}", serde_json::to_string_pretty(&list)?);
                    Ok(())
                }
                "sync-contacts" => {
                    let max_pages = flag_val(&args, "--max-pages")
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(30);
                    let list = wechat::sync_contacts(&cfg, max_pages, force)?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "ok": true,
                            "count": list.len(),
                            "contacts": list,
                        }))?
                    );
                    Ok(())
                }
                "send" => {
                    let target = args
                        .get(2)
                        .ok_or_else(|| anyhow!("usage: aginx-android wechat send <name_or_uid> <text> [--force]"))?;
                    let text = args
                        .get(3)
                        .ok_or_else(|| anyhow!("usage: aginx-android wechat send <name_or_uid> <text> [--force]"))?;
                    let res = wechat::send_message(&cfg, target, text, force)?;
                    println!("{}", serde_json::to_string_pretty(&res)?);
                    Ok(())
                }
                "poll-notifications" => {
                    let list = wechat::poll_notifications(&cfg)?;
                    println!("{}", serde_json::to_string_pretty(&list)?);
                    Ok(())
                }
                "clip" => {
                    let text = args
                        .get(2)
                        .ok_or_else(|| anyhow!("usage: aginx-android wechat clip <text>"))?;
                    wechat::set_clipboard_utf8(&cfg, text)?;
                    println!("{}", serde_json::to_string_pretty(&json!({ "ok": true }))?);
                    Ok(())
                }
                other => anyhow::bail!(
                    "unknown wechat subcommand '{other}' (expected: enable-mode-a | status | contacts | sync-contacts | send | poll-notifications | clip)"
                ),
            }
        }
        "exec" => {
            let (as_shell, rest) = if args.get(1).map(|s| s.as_str()) == Some("--shell") {
                (true, &args[2..])
            } else {
                (false, &args[1..])
            };
            let code = if as_shell {
                runtime::exec_in_container_as_shell(&cfg, rest)?
            } else {
                runtime::exec_in_container(&cfg, rest)?
            };
            std::process::exit(code);
        }
        "wayland-bridge" => {
            let sock = flag_val(&args, "--socket")
                .map(PathBuf::from)
                .unwrap_or_else(|| cfg.run_dir.join("xdg/wayland-0"));
            let fb = flag_val(&args, "--fb")
                .map(PathBuf::from)
                .unwrap_or_else(|| cfg.run_dir.join("fb.bin"));
            let input_sock = flag_val(&args, "--input-sock")
                .map(PathBuf::from)
                .unwrap_or_else(|| cfg.run_dir.join("input.sock"));
            let touch_fifo = flag_val(&args, "--touch-fifo").map(PathBuf::from);
            wayland_stub::serve(
                &sock,
                &fb,
                &input_sock,
                touch_fifo.as_deref(),
                cfg.width,
                cfg.height,
            )?;
            Ok(())
        }
        "screenshot" => {
            let out = args
                .get(1)
                .ok_or_else(|| anyhow!("usage: aginx-android screenshot <out.ppm>"))?;
            let fb = cfg.run_dir.join("fb.bin");
            let (w, h, seq) = wayland_stub::dump_fb_ppm(&fb, &PathBuf::from(out))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "ok": true,
                    "path": out,
                    "width": w,
                    "height": h,
                    "frame_seq": seq,
                }))?
            );
            Ok(())
        }
        "touch" => {
            // Helper for testing/scripting: `aginx-android touch down 0 540 1170` | `move 0 x y` | `up 0`
            let action = args.get(1).map(|s| s.as_str()).unwrap_or("");
            let slot: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let msg = match action {
                "down" | "D" => {
                    let x: i32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(540);
                    let y: i32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(1170);
                    format!("D {slot} {x} {y}")
                }
                "move" | "M" => {
                    let x: i32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(540);
                    let y: i32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(1170);
                    format!("M {slot} {x} {y}")
                }
                "up" | "U" => format!("U {slot}"),
                _ => anyhow::bail!("usage: aginx-android touch <down|move|up> <slot> [x y]"),
            };
            #[cfg(unix)]
            {
                let sock = std::os::unix::net::UnixDatagram::unbound()?;
                sock.send_to(msg.as_bytes(), cfg.run_dir.join("input.sock"))?;
            }
            println!("{{\"ok\":true,\"sent\":\"{msg}\"}}");
            Ok(())
        }
        _ => {
            eprintln!(
                "aginx-android — Baize Lightweight Android Container Runtime\n\
                 usage: aginx-android check\n\
                        aginx-android init --system <system.img> --vendor <vendor.img> [--symlink]\n\
                        aginx-android start [--wayland] [--sw-gpu] [--no-net]\n\
                        aginx-android install <app.apk> | uninstall <pkg>\n\
                        aginx-android sync-apps | capsule-setup | launch <pkg> [activity]\n\
                        aginx-android stop | status | freeze | thaw\n\
                        aginx-android exec <cmd...>"
            );
            std::process::exit(2);
        }
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("aginx-android: {e:#}");
        std::process::exit(1);
    }
}
