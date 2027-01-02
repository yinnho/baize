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

mod images;
mod preflight;
mod runtime;
mod wayland_stub;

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
        "exec" => {
            let rest = &args[1..];
            let code = runtime::exec_in_container(&cfg, rest)?;
            std::process::exit(code);
        }
        "wayland-bridge" => {
            let sock = flag_val(&args, "--socket")
                .map(PathBuf::from)
                .unwrap_or_else(|| cfg.run_dir.join("xdg/wayland-0"));
            wayland_stub::serve(&sock, cfg.width, cfg.height)?;
            Ok(())
        }
        _ => {
            eprintln!(
                "aginx-android — Baize Lightweight Android Container Runtime\n\
                 usage: aginx-android check\n\
                        aginx-android init --system <system.img> --vendor <vendor.img> [--symlink]\n\
                        aginx-android start [--wayland] [--no-net]\n\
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
