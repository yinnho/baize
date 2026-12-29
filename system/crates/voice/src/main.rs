//! `aginx-voice` — Native Voice Wake, Cloud/Local ASR, TTS, Dictation, and Volume-Key Daemon.
//!
//! Hardware buttons (D14 `[input.ptt]`):
//! - **Volume+**: Volume Up (`+6`, persisted to `/var/lib/aginx/voice/vol`, OSD via `vol_hud`).
//! - **Volume-**: short tap (`< 350ms`) = Volume Down (`-6`); long hold (`>= 350ms`) = PTT voice.
//!
//! CLI diagnostics:
//!   `aginx-voice --say "文本"`
//!   `aginx-voice --hear <wav>`
//!   `aginx-voice --inject "文本"`
//!   `aginx-voice --script`
//!   `aginx-voice --face`

mod asr_text;
mod audio;
mod cloud_asr;
mod dsp;
mod exec;
mod face;
mod protocol;
mod ptt;
mod wake;

use exec::{
    agent_sock, boot_net_arm, boot_net_tick, chat_front, clean_for_tts, front_bin, join_wifi,
    net_check, roster_hit, status_text,
};
use protocol::{Act, Ev, Out, PowerAction, Vm};
use std::process::Command;
use std::time::{Duration, Instant};

const VOL_STEP: i32 = 6;
const VOL_DOWN_HOLD_PTT: Duration = Duration::from_millis(350);

fn make_vm() -> Vm {
    let key = std::env::var("AGINX_POWER_KEY")
        .ok()
        .map(|v| protocol::norm(&v))
        .filter(|v| !v.is_empty());
    eprintln!(
        "aginx-voice: power key {}",
        if key.is_some() { "set" } else { "unset" }
    );
    let mut vm = if agent_sock().is_some() || front_bin().is_some() || face::phone_ui_active() {
        Vm::with_front()
    } else {
        Vm::new()
    };
    vm.set_phone_ui(face::phone_ui_active());
    vm.with_power_key(key)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--say") => {
            let text = args.get(2).expect("usage: aginx-voice --say <text>");
            let brain = audio::Brain::from_env();
            say(text, brain.as_ref());
        }
        Some("--hear") => {
            let path = args.get(2).expect("usage: aginx-voice --hear <wav>");
            let brain = audio::Brain::from_env();
            let vcfg = wake::VoiceConfig::load(&wake::default_home_dir());
            let wav = std::fs::read(path).expect("read wav");
            let text = hear_with_cfg(&wav, &vcfg, brain.as_ref(), false).expect("asr failed");
            println!("{text}");
        }
        Some("--inject") => {
            let text = args
                .get(2)
                .expect("usage: aginx-voice --inject <text>")
                .clone();
            let mut vm = make_vm();
            face::set_line(Some(&text));
            face::write();
            let outs = vm.step(Ev::Heard(text));
            run_outs(&mut vm, outs, None);
        }
        Some("--script") => {
            let brain = audio::Brain::from_env();
            let mut vm = make_vm();
            face::write();
            let mut line = String::new();
            let mut step = 0usize;
            loop {
                line.clear();
                match std::io::stdin().read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let t = line.trim_end_matches('\n');
                        if t.is_empty() {
                            continue;
                        }
                        step += 1;
                        eprintln!("aginx-voice: script step {step}");
                        let outs = vm.step(Ev::Heard(t.to_string()));
                        run_outs(&mut vm, outs, brain.as_ref());
                    }
                }
            }
        }
        Some("--face") => match face::read() {
            Some(s) => println!("{s}"),
            None => println!("(no face)"),
        },
        _ => daemon(),
    }
}

fn daemon() {
    let brain = audio::Brain::from_env();
    let mut vm = make_vm();
    let mut ptt = ptt::Ptt::open();
    if ptt.is_none() {
        eprintln!(
            "aginx-voice: no {} — hardware volume/PTT keys unavailable",
            hwd::load_or_exit().input.ptt.device
        );
    }
    face::write();
    eprintln!(
        "aginx-voice: up (local={}, brain={}, keys={})",
        audio::local_voice_ready(),
        brain.is_some(),
        ptt.as_ref()
            .map(|p| p.devs())
            .unwrap_or_else(|| "none".into())
    );
    let mut boot_net = boot_net_arm();

    let mut voice_cfg_watch = wake::VoiceConfigWatcher::new(wake::default_home_dir());
    let mut wake_router = wake::WakeRouter::new();
    let mut wake_cap: Option<audio::WakeCapture> = None;
    let mut wake_resume_at: Option<Instant> = None;
    let mut wake_in_speech = false;
    {
        let cfg = voice_cfg_watch.config();
        let chain = audio::CloudAsrConfig::resolve_chain(cfg);
        let has_cloud = !chain.is_empty();
        let cloud_desc = if !has_cloud {
            "none".to_string()
        } else {
            chain
                .iter()
                .map(|c| c.describe())
                .collect::<Vec<_>>()
                .join(" -> ")
        };
        let warm_asr = audio::should_warm_local_asr(cfg, has_cloud, audio::local_asr_ready());
        let warm_tts = audio::should_warm_local_tts(cfg, audio::local_tts_ready());
        if warm_asr {
            audio::warm_local_asr();
        }
        if warm_tts {
            audio::warm_local_tts();
        }
        eprintln!(
            "aginx-voice: wake mode={} wake_words={:?} awake_window={}s auto_speak={} asr_provider={} cloud_asr={} local_asr={} warm=(asr:{},tts:{})",
            cfg.mode.as_str(),
            cfg.wake_words,
            cfg.awake_window_secs,
            cfg.auto_speak,
            cfg.asr_provider,
            cloud_desc,
            audio::local_asr_ready(),
            warm_asr,
            warm_tts
        );
        sync_voice_state(cfg, wake_router.is_awake(Instant::now()), false, false, false);
    }

    let mut capturing: Option<std::process::Child> = None;
    let mut screen_hold = false;
    let mut screen_dictate = false;
    let mut dictate_since: Option<Instant> = None;
    // Volume- press timestamp: short tap (<350ms) = Vol-6 without touching mic;
    // hold (>=350ms) engages PTT voice capture until release.
    let mut vol_down_since: Option<Instant> = None;
    let mut ptt_holding = false;

    let mut last_tick = Instant::now();
    const IDLE_LOCAL_VOICE_TTL: Duration = Duration::from_secs(300);
    let mut last_reap = Instant::now();

    loop {
        if voice_cfg_watch.poll() {
            let cfg = voice_cfg_watch.config();
            eprintln!(
                "aginx-voice: reloaded voice.toml mode={} wake_words={:?} aliases={:?} awake={}s",
                cfg.mode.as_str(),
                cfg.wake_words,
                cfg.wake_aliases,
                cfg.awake_window_secs
            );
            let has_cloud = !audio::CloudAsrConfig::resolve_chain(cfg).is_empty();
            if cfg.mode != wake::VoiceMode::Wake {
                pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
                wake_router.reset();
            }
            if audio::should_warm_local_asr(cfg, has_cloud, audio::local_asr_ready()) {
                audio::warm_local_asr();
            } else if audio::stop_local_asr() {
                eprintln!("aginx-voice: stopped resident aginx-asr (ptt/cloud mode)");
            }
            if audio::should_warm_local_tts(cfg, audio::local_tts_ready()) {
                audio::warm_local_tts();
            } else if audio::stop_local_tts() {
                eprintln!("aginx-voice: stopped resident aginx-tts (auto_speak=false)");
            }
            sync_voice_state(
                cfg,
                wake_router.is_awake(Instant::now()),
                wake_in_speech,
                false,
                false,
            );
        }

        if last_reap.elapsed() >= Duration::from_secs(30) {
            last_reap = Instant::now();
            let cfg = voice_cfg_watch.config();
            let has_cloud = !audio::CloudAsrConfig::resolve_chain(cfg).is_empty();
            let asr_ttl = if audio::should_warm_local_asr(cfg, has_cloud, audio::local_asr_ready())
            {
                None
            } else {
                Some(IDLE_LOCAL_VOICE_TTL)
            };
            let tts_ttl = if audio::should_warm_local_tts(cfg, audio::local_tts_ready()) {
                None
            } else {
                Some(IDLE_LOCAL_VOICE_TTL)
            };
            let (reaped_asr, reaped_tts) = audio::reap_idle_local_voice(asr_ttl, tts_ttl);
            if reaped_asr {
                eprintln!("aginx-voice: reaped idle local aginx-asr");
            }
            if reaped_tts {
                eprintln!("aginx-voice: reaped idle local aginx-tts");
            }
        }

        if wake_router.expire_if_due(Instant::now()) {
            eprintln!("aginx-voice: awake window expired -> standby");
            sync_voice_state(
                voice_cfg_watch.config(),
                false,
                wake_in_speech,
                false,
                false,
            );
        }

        let want_wake_cap = voice_cfg_watch.config().mode == wake::VoiceMode::Wake
            && audio::asr_backend_ready(voice_cfg_watch.config())
            && capturing.is_none()
            && !ptt_holding
            && !screen_hold
            && !screen_dictate
            && !std::path::Path::new(face::HOLD_FILE).exists()
            && !std::path::Path::new(face::DICTATE_FILE).exists()
            && wake_resume_at.is_none_or(|t| Instant::now() >= t);
        if want_wake_cap && wake_cap.is_none() {
            wake_resume_at = None;
            wake_cap = Some(audio::WakeCapture::start());
            sync_voice_state(
                voice_cfg_watch.config(),
                wake_router.is_awake(Instant::now()),
                false,
                false,
                false,
            );
        } else if !want_wake_cap && wake_cap.is_some() {
            pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
        }

        // ---- Hardware Volume+ / Volume- (and long-hold Volume- PTT) ----
        let wait_ms = if wake_cap.is_some()
            || screen_hold
            || screen_dictate
            || vol_down_since.is_some()
        {
            50
        } else {
            200
        };
        if let Some(p) = ptt.as_mut() {
            for ev in p.wait(wait_ms) {
                match ev {
                    ptt::PttEv::VolUp => {
                        let v = audio::vol_step(VOL_STEP);
                        eprintln!("aginx-voice: volume up -> {v}");
                        face::write_vol_hud(v);
                    }
                    ptt::PttEv::VolDownPress => {
                        if vol_down_since.is_none() {
                            vol_down_since = Some(Instant::now());
                        }
                    }
                    ptt::PttEv::VolDownRelease => {
                        let held_since = vol_down_since.take();
                        if !ptt_holding {
                            // Short tap Volume-: decrease system volume cleanly without opening mic
                            if held_since.is_some() {
                                let v = audio::vol_step(-VOL_STEP);
                                eprintln!("aginx-voice: volume down -> {v}");
                                face::write_vol_hud(v);
                            }
                            continue;
                        }
                        ptt_holding = false;
                        if let Some(mut c) = capturing.take() {
                            std::thread::sleep(Duration::from_millis(450));
                            let _ = c.kill();
                            let _ = c.wait();
                            if let Some(wav) = audio::capture_take() {
                                face::write();
                                sync_voice_state(
                                    voice_cfg_watch.config(),
                                    false,
                                    false,
                                    true,
                                    false,
                                );
                                match hear_with_cfg(
                                    &wav,
                                    voice_cfg_watch.config(),
                                    brain.as_ref(),
                                    false,
                                ) {
                                    Ok(text) => {
                                        eprintln!("aginx-voice: heard {text:?}");
                                        face::set_line(Some(&text));
                                        face::write();
                                        vm.set_phone_ui(face::phone_ui_active());
                                        let outs = vm.step(Ev::Heard(text));
                                        run_outs(&mut vm, outs, brain.as_ref());
                                    }
                                    Err(e) => {
                                        eprintln!("aginx-voice: asr {e}");
                                        miss_on_face();
                                    }
                                }
                            } else {
                                miss_on_face();
                            }
                            wake_resume_at = Some(Instant::now() + Duration::from_millis(200));
                            sync_voice_state(
                                voice_cfg_watch.config(),
                                false,
                                false,
                                false,
                                false,
                            );
                        }
                    }
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(wait_ms as u64));
        }

        // Engage hardware PTT only after Volume- has been held >= 350ms
        if let Some(since) = vol_down_since
            && !ptt_holding
            && since.elapsed() >= VOL_DOWN_HOLD_PTT
        {
            ptt_holding = true;
            face::clear_speak_request();
            pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
            wake_router.reset();
            if capturing.is_none() {
                std::thread::sleep(Duration::from_millis(50));
                match audio::capture_start() {
                    Ok(c) => {
                        capturing = Some(c);
                        eprintln!("aginx-voice: ptt cap start");
                        face::set_line(None);
                        face::write();
                        sync_voice_state(voice_cfg_watch.config(), true, true, false, false);
                    }
                    Err(e) => eprintln!("aginx-voice: ptt cap start {e}"),
                }
            }
        }

        // ---- On-screen voice hold (/run/aginx-voice/hold) ----
        {
            let want = std::path::Path::new(face::HOLD_FILE).exists();
            if want && !screen_hold {
                screen_hold = true;
                face::clear_speak_request();
                pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
                wake_router.reset();
                if capturing.is_none() {
                    std::thread::sleep(Duration::from_millis(60));
                    match audio::capture_start() {
                        Ok(c) => {
                            capturing = Some(c);
                            eprintln!("aginx-voice: cap start");
                            face::set_line(None);
                            face::write();
                        }
                        Err(e) => eprintln!("aginx-voice: cap start {e}"),
                    }
                }
            } else if !want && screen_hold {
                screen_hold = false;
                if let Some(mut c) = capturing.take() {
                    std::thread::sleep(Duration::from_millis(380));
                    let _ = c.kill();
                    let _ = c.wait();
                    if let Some(wav) = audio::capture_take() {
                        face::write();
                        sync_voice_state(voice_cfg_watch.config(), false, false, true, false);
                        match hear_with_cfg(&wav, voice_cfg_watch.config(), brain.as_ref(), false) {
                            Ok(text) => {
                                eprintln!("aginx-voice: heard {text:?}");
                                face::set_line(Some(&text));
                                face::write();
                                vm.set_phone_ui(face::phone_ui_active());
                                let outs = vm.step(Ev::Heard(text));
                                run_outs(&mut vm, outs, brain.as_ref());
                            }
                            Err(e) => {
                                eprintln!("aginx-voice: asr {e}");
                                miss_on_face();
                            }
                        }
                    } else {
                        eprintln!("aginx-voice: cap empty");
                        miss_on_face();
                    }
                    wake_resume_at = Some(Instant::now() + Duration::from_millis(200));
                    sync_voice_state(voice_cfg_watch.config(), false, false, false, false);
                }
            }
        }

        // ---- Keyboard pure dictation (/run/aginx-voice/dictate -> dictated) ----
        {
            let want_file = std::path::Path::new(face::DICTATE_FILE).exists();
            let timed_out =
                dictate_since.is_some_and(|t| t.elapsed() >= Duration::from_secs(18));
            let want = want_file && !timed_out;
            if want && !screen_dictate && !screen_hold {
                screen_dictate = true;
                dictate_since = Some(Instant::now());
                face::clear_speak_request();
                face::clear_dictated();
                pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
                wake_router.reset();
                if capturing.is_none() {
                    std::thread::sleep(Duration::from_millis(50));
                    match audio::capture_start() {
                        Ok(c) => {
                            capturing = Some(c);
                            eprintln!("aginx-voice: dictate cap start");
                            let cfg = voice_cfg_watch.config();
                            face::write_voice_state(
                                cfg.mode.as_str(),
                                "dictating",
                                cfg.primary_wake_word(),
                            );
                        }
                        Err(e) => {
                            eprintln!("aginx-voice: dictate cap start {e}");
                            face::write_dictated_error("麦克风未就绪");
                        }
                    }
                }
            } else if !want && screen_dictate {
                screen_dictate = false;
                dictate_since = None;
                let _ = std::fs::remove_file(face::DICTATE_FILE);
                if let Some(mut c) = capturing.take() {
                    std::thread::sleep(Duration::from_millis(320));
                    let _ = c.kill();
                    let _ = c.wait();
                    if let Some(wav) = audio::capture_take() {
                        sync_voice_state(voice_cfg_watch.config(), false, false, true, false);
                        match hear_with_cfg(&wav, voice_cfg_watch.config(), brain.as_ref(), false) {
                            Ok(text) if !text.trim().is_empty() => {
                                eprintln!("aginx-voice: dictated {:?}", text.trim());
                                face::write_dictated_text(text.trim());
                            }
                            Ok(_) => {
                                eprintln!("aginx-voice: dictate empty text");
                                face::write_dictated_error("没听清，请重试");
                            }
                            Err(e) => {
                                eprintln!("aginx-voice: dictate asr {e}");
                                face::write_dictated_error("没听清，请重试");
                            }
                        }
                    } else {
                        eprintln!("aginx-voice: dictate cap empty");
                        face::write_dictated_error("录音为空，请重试");
                    }
                    wake_resume_at = Some(Instant::now() + Duration::from_millis(200));
                    sync_voice_state(voice_cfg_watch.config(), false, false, false, false);
                }
            }
        }

        // ---- Hands-free wake-word VAD stream ----
        if capturing.is_none() && !screen_hold && !screen_dictate && !ptt_holding {
            let mut utterances: Vec<Vec<u8>> = Vec::new();
            if let Some(cap) = wake_cap.as_ref() {
                while let Some(ev) = cap.try_recv() {
                    match ev {
                        audio::WakeAudioEv::SpeechActive(active) => {
                            wake_in_speech = active;
                            if wake_router.is_awake(Instant::now()) {
                                sync_voice_state(
                                    voice_cfg_watch.config(),
                                    true,
                                    wake_in_speech,
                                    false,
                                    false,
                                );
                            }
                        }
                        audio::WakeAudioEv::Utterance(wav) => {
                            utterances.push(wav);
                        }
                    }
                }
            }
            for wav in utterances {
                let was_awake = wake_router.is_awake(Instant::now());
                let cfg = voice_cfg_watch.config().clone();
                if was_awake {
                    sync_voice_state(&cfg, true, false, true, false);
                }
                let used_standby_local = !was_awake && audio::local_asr_ready();
                match hear_with_cfg(&wav, &cfg, brain.as_ref(), used_standby_local) {
                    Ok(raw_text) => {
                        let decision = wake_router.decide(&raw_text, Instant::now(), &cfg);
                        match decision {
                            wake::WakeDecision::WakeAck { wake_word } => {
                                eprintln!(
                                    "aginx-voice: wake ack ({wake_word:?}) from {raw_text:?}"
                                );
                                pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
                                sync_voice_state(&cfg, true, false, false, false);
                                if cfg.auto_speak {
                                    std::thread::sleep(Duration::from_millis(80));
                                    say("我在", brain.as_ref());
                                }
                                wake_router.arm_awake(Instant::now(), cfg.awake_window_secs);
                                wake_resume_at =
                                    Some(Instant::now() + Duration::from_millis(240));
                                sync_voice_state(&cfg, true, false, false, false);
                            }
                            wake::WakeDecision::Command { text, woke_by } => {
                                let final_text = if used_standby_local && woke_by.is_some() {
                                    if let Some(cloud) = audio::CloudAsrConfig::resolve(&cfg) {
                                        sync_voice_state(&cfg, true, false, true, false);
                                        match audio::cloud_asr(
                                            &wav,
                                            &cloud,
                                            cfg.primary_wake_word(),
                                        ) {
                                            Ok(cloud_raw) => {
                                                let upgraded =
                                                    wake::match_wake_prefix(&cloud_raw, &cfg)
                                                        .map(|(_, rem)| rem)
                                                        .filter(|r| !r.trim().is_empty())
                                                        .unwrap_or(cloud_raw);
                                                eprintln!(
                                                    "aginx-voice: cloud upgraded oneshot {:?} -> {:?}",
                                                    text, upgraded
                                                );
                                                upgraded
                                            }
                                            Err(e) => {
                                                eprintln!(
                                                    "aginx-voice: cloud upgrade failed ({e}), keeping local"
                                                );
                                                text
                                            }
                                        }
                                    } else {
                                        text
                                    }
                                } else {
                                    text
                                };
                                eprintln!(
                                    "aginx-voice: wake cmd {:?} (by={:?}, raw={:?})",
                                    final_text, woke_by, raw_text
                                );
                                face::clear_speak_request();
                                face::set_line(Some(&final_text));
                                face::write();
                                vm.set_phone_ui(face::phone_ui_active());
                                let outs = vm.step(Ev::Heard(final_text));
                                let will_speak = outs.iter().any(|o| matches!(o, Out::Speak(_)));
                                if will_speak {
                                    pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
                                    sync_voice_state(&cfg, false, false, false, true);
                                    std::thread::sleep(Duration::from_millis(80));
                                }
                                run_outs(&mut vm, outs, brain.as_ref());
                                if will_speak {
                                    wake_resume_at =
                                        Some(Instant::now() + Duration::from_millis(320));
                                }
                                sync_voice_state(
                                    &cfg,
                                    wake_router.is_awake(Instant::now()),
                                    false,
                                    false,
                                    false,
                                );
                            }
                            wake::WakeDecision::CancelAwake => {
                                eprintln!("aginx-voice: wake canceled by {raw_text:?}");
                                sync_voice_state(&cfg, false, false, false, false);
                            }
                            wake::WakeDecision::IgnoreStandby => {
                                eprintln!("aginx-voice: standby ignored {raw_text:?}");
                            }
                        }
                    }
                    Err(e) => {
                        if was_awake {
                            eprintln!("aginx-voice: wake awake asr {e}");
                            sync_voice_state(
                                voice_cfg_watch.config(),
                                wake_router.is_awake(Instant::now()),
                                false,
                                false,
                                false,
                            );
                        }
                    }
                }
            }
        }

        // ---- Phone Shell TTS playback request (/run/aginx-voice/speak) ----
        if capturing.is_none()
            && !screen_hold
            && let Some(req) = face::take_speak_request()
        {
            let clean = clean_for_tts(&req);
            let cfg = voice_cfg_watch.config().clone();
            if !clean.is_empty() && cfg.auto_speak {
                pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
                sync_voice_state(&cfg, false, false, false, true);
                std::thread::sleep(Duration::from_millis(80));
                eprintln!("aginx-voice: speak_req {clean}");
                let _ = vm.inject_say(&clean);
                say(&clean, brain.as_ref());
                if cfg.followup_window_secs > 0 && cfg.mode == wake::VoiceMode::Wake {
                    wake_router.arm_awake(Instant::now(), cfg.followup_window_secs);
                }
                wake_resume_at = Some(Instant::now() + Duration::from_millis(320));
                sync_voice_state(
                    &cfg,
                    wake_router.is_awake(Instant::now()),
                    false,
                    false,
                    false,
                );
            }
        }

        boot_net_tick(&mut boot_net);

        let now = Instant::now();
        let outs = vm.step(Ev::Tick(
            now.duration_since(last_tick).as_millis() as u32
        ));
        last_tick = now;
        if !outs.is_empty() {
            run_outs(&mut vm, outs, brain.as_ref());
        }
    }
}

fn pause_wake_cap(wake_cap: &mut Option<audio::WakeCapture>, wake_in_speech: &mut bool) {
    if let Some(cap) = wake_cap.take() {
        cap.stop();
    }
    *wake_in_speech = false;
}

fn sync_voice_state(
    cfg: &wake::VoiceConfig,
    awake: bool,
    listening: bool,
    recognizing: bool,
    speaking: bool,
) {
    let state = if speaking {
        "speaking"
    } else if recognizing {
        "recognizing"
    } else if awake && listening {
        "listening"
    } else if awake {
        "awake"
    } else if cfg.mode == wake::VoiceMode::Wake {
        "standby"
    } else {
        "ptt"
    };
    face::write_voice_state(cfg.mode.as_str(), state, cfg.primary_wake_word());
}

fn miss_on_face() {
    face::set_line(Some("没听懂"));
    face::write();
    if face::phone_ui_active() {
        face::write_heard_error("没听清，请再说一次");
    }
}

fn say(text: &str, brain: Option<&audio::Brain>) {
    if audio::local_tts_ready() {
        match audio::local_speak(text) {
            Ok(()) => return,
            Err(e) => eprintln!("aginx-voice: local tts {e}"),
        }
    }
    if let Some(b) = brain {
        if let Err(e) = b.speak(text) {
            eprintln!("aginx-voice: tts {e}");
        }
    } else {
        eprintln!("aginx-voice: (mute) {text}");
    }
}

fn hear_with_cfg(
    wav: &[u8],
    cfg: &wake::VoiceConfig,
    brain: Option<&audio::Brain>,
    prefer_local_for_standby: bool,
) -> Result<String, String> {
    if prefer_local_for_standby && audio::local_asr_ready() {
        return audio::local_asr(wav);
    }
    let cloud_chain = audio::CloudAsrConfig::resolve_chain(cfg);
    if !cloud_chain.is_empty() {
        let mut last_err = String::new();
        for cloud in &cloud_chain {
            match audio::cloud_asr(wav, cloud, cfg.primary_wake_word()) {
                Ok(text) => {
                    eprintln!("aginx-voice: cloud asr ({}) -> {:?}", cloud.describe(), text);
                    return Ok(text);
                }
                Err(e) => {
                    eprintln!("aginx-voice: {e}");
                    last_err = e;
                }
            }
        }
        if audio::local_asr_ready() {
            eprintln!("aginx-voice: falling back to local aginx-asr");
            return audio::local_asr(wav);
        }
        return Err(last_err);
    }
    if audio::local_asr_ready() {
        return audio::local_asr(wav);
    }
    match brain {
        Some(b) => b.asr(wav),
        None => Err("no asr backend (set SILICONFLOW_API_KEY or GROQ_API_KEY in /etc/aginx/env, or install aginx-asr)".into()),
    }
}

fn run_outs(vm: &mut Vm, outs: Vec<Out>, brain: Option<&audio::Brain>) {
    let mut followups: Vec<Ev> = Vec::new();
    for o in outs {
        match o {
            Out::Say(s) => {
                eprintln!("aginx-voice: say {s}");
                face::set_line(Some(&s));
            }
            Out::Speak(s) => {
                eprintln!("aginx-voice: speak {s}");
                face::set_line(Some(&s));
                face::write();
                say(&s, brain);
            }
            Out::Act(a) => match a {
                Act::NetConnect => {
                    face::write();
                    followups.push(Ev::NetState(net_check()));
                }
                Act::Join { ssid, psk } => {
                    face::write();
                    followups.push(Ev::JoinDone(join_wifi(&ssid, &psk)));
                }
                Act::Status => {
                    let o = vm.inject_say(&status_text());
                    if let Out::Say(s) = o {
                        eprintln!("aginx-voice: say {s}");
                        face::set_line(Some(&s));
                    }
                }
                Act::PowerExec { action } => {
                    std::thread::sleep(Duration::from_millis(1500));
                    let arg = match action {
                        PowerAction::Poweroff => "poweroff",
                        PowerAction::Reboot => "reboot",
                    };
                    eprintln!("aginx-voice: power exec {arg}");
                    let _ = Command::new("/usr/bin/aginx-reboot").arg(arg).spawn();
                }
                Act::Chat(text) => {
                    face::write();
                    if face::phone_ui_active() {
                        eprintln!("aginx-voice: handoff to phone_ui {text:?}");
                        face::write_heard_text(&text);
                        face::set_line(Some(&text));
                        face::stage_result();
                        continue;
                    }
                    let hit = roster_hit(&text);
                    if let Some(n) = &hit {
                        eprintln!("aginx-voice: roster {n}");
                    }
                    let sess = hit.unwrap_or_else(|| "system".to_string());
                    eprintln!("aginx-voice: session {sess}");
                    let reply = match chat_front(&text, Some(&sess)) {
                        Ok(r) => r,
                        Err(e) => {
                            eprintln!("aginx-voice: front {e}");
                            "现在连不上智能体，请稍后再试。".to_string()
                        }
                    };
                    let line = clean_for_tts(&reply);
                    eprintln!("aginx-voice: say {line}");
                    face::set_line(Some(&format!("{text}\n{line}")));
                    face::stage_result();
                }
            },
        }
    }
    if !face::result_standing() {
        face::write();
    }
    for ev in followups {
        let outs = vm.step(ev);
        run_outs(vm, outs, brain);
    }
    face::flush_pending();
}
