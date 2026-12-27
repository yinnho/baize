//! aginx-voice — 语音对话守护（M42a，产品定义 2026-09-05：手机即智能体）。
//!
//! 产品面唯一的输入是语音（PTT=按住音量下键）和眼（M42b/M42g），输出是脸
//! （/run/aginx-voice/face → aterm 渲染）和嘴（TTS）。**拉式语音**（2026-09-04
//! 用户收据：识别和回应都是毫秒级，唯独嘴是慢车道）——回应默认只上脸，
//! 用户点名（「你说给我听」「念一下」「再念一遍」）才出声。协议是**命令
//! 优先**的封闭词表状态机（protocol.rs，2026-09-06 重设计：无驻留态，机器
//! 缺什么自己补什么——连网先查现状再试记忆，最后才睁眼等码），没有 LLM
//! ——WiFi 必须在 LLM 可用之前连得上。
//!
//! **一眼自举（M42c）**：AGINXPAIR1 配对码是 WiFi+身份的超集，眼取景命中
//! 即 Act::PairApply——连网 + 身份三件进 /etc/aginx/env + 快速校时 + 拉起
//! 母体两单元，不回读不确认。秘密只在 env 文件里，永不上脸/日志。
//!
//! **前台模式（N2②）**：env `VOICED_FRONT=<aginx 路由器路径>` 时自由文本
//! （封闭词表 miss）改投新前台——`aginx agent send`（母体/化身光标，
//! AGINX_SOCK 决定找哪台 server）。封闭词表仍本地优先（离线地板），
//! 前台不可达落回地板话。不设此 env = 老行为分毫不动。
//!
//! 调试面（收据阶梯，从嘴/耳单器官到全环）：
//!   aginx-voice --say "文本"          只测嘴（TTS→扬声器）
//!   aginx-voice --hear <wav文件>      只测耳（WAV→ASR→打印文本）
//!   aginx-voice --inject "文本"       喂状态机走全流程（不出声，Act 真执行）
//!   aginx-voice --script              stdin 每行一条 Heard，同一 Vm 跨步（多步流）
//!   aginx-voice --face                打印当前屏面 JSON
//!
//! 没有嘴耳同开的回环自检：M18 的硬件收据写明 MM1 边放边采会把放音叠
//! 进采集（数字回环是失真副本，880Hz 可验、语音不可认，2026-09-04 实测
//! ASR 出"うん、うん"）——产品路径本来也是顺序的：PTT 采完才 TTS。

mod asr_text;
mod audio;
mod call;
mod cloud_asr;
mod dsp;
mod exec;
mod eye;
mod face;
mod protocol;
mod ptt;
mod wake;

use call::{call_classify, call_hangup, call_lookup, call_spawn, CallView};
use exec::{
    agent_sock, boot_net_arm, boot_net_tick, chat_front, clean_for_tts, front_bin, join_wifi,
    net_check, pair_apply, roster_hit, status_text,
};
use eye::{
    eye_af_ready, eye_decode_qr, eye_read_text, eye_respawn, eye_shut, eye_start, eye_stop,
    scan_qr, EyeExit, EyeView, EYE_RETRIES, EYE_STUCK_SECS, EYE_VIEW_SECS, OCR_EYE_SPACING_SECS,
};
use protocol::{Act, CallEnd, Ev, Out, PowerAction, Vm};
use std::process::Command;
use std::time::{Duration, Instant};

/// Vm 构造口：前台模式（原生 aginx-agent 或 VOICED_FRONT）开 with_front，否则老 Vm。
/// 面法B：AGINX_POWER_KEY 从 /etc/aginx/env 经 unit env_file 进程环境，
/// norm 后注入（与 Heard 同一归一化——口令怎么说的就怎么比）；空值/缺键
/// = 未设置 = fail-closed。值只进 Vm，永不回显/入日志（日志只记 set/unset）。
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
            let text = args.get(2).expect("usage: aginx-voice --inject <text>").clone();
            let mut vm = make_vm();
            // v4③：transcript 与 PTT 同法上脸（term 光标面打出）；词表应答
            // 随 run_outs 的 Say/Speak 换行。旧结果面随 face::write 的
            // result=false 下降沿由 term 自拆（v4⑥ 同步失效线）。
            face::set_line(Some(&text));
            face::write(false);
            let outs = vm.step(Ev::Heard(text));
            run_outs(&mut vm, outs, None, &mut None, &mut None);
        }
        Some("--script") => {
            // 收据阶梯：stdin 每行一条 Heard，同一个 Vm 跨步保持（--inject
            // 一次一进程，扫码→确认这种多步流跑不完整）。run_outs 在步间阻塞
            // ——相机/TTS 落完才读下一行，喂两行也能按序走完。
            let brain = audio::Brain::from_env();
            let mut vm = make_vm();
            face::write(false);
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
                        // 只记步数不记原文——stdin 可能含口令，日志零回显。
                        step += 1;
                        eprintln!("aginx-voice: script step {step}");
                        let outs = vm.step(Ev::Heard(t.to_string()));
                        run_outs(&mut vm, outs, brain.as_ref(), &mut None, &mut None);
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
            "aginx-voice: no {} — PTT dead, face only",
            hwd::load_or_exit().input.ptt.device
        );
    }
    face::write(false);
    eprintln!(
        "aginx-voice: up (local={}, brain={}, ptt={})",
        audio::local_voice_ready(),
        brain.is_some(),
        ptt.as_ref()
            .map(|p| p.devs())
            .unwrap_or_else(|| "none".into())
    );
    // #282 开机等网：光标面上「正在联网…」→ internet ok → 问候。
    let mut boot_net = boot_net_arm();

    // 免手触自定义唤醒词配置（热重载 /home/ui/voice.toml）+ 连续流式 VAD 采集器。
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
        // 按需预载：仅在 Wake 常驻唤醒 / 无云端 ASR 时预热本地 aginx-asr（~310MB），
        // 仅在 auto_speak=true 时预热本地 aginx-tts（~285MB）；其余一律按需懒起 + 空闲回收。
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
    // 音量下键按下时刻：短按(<300ms)=音量−10、长按=PTT（M42e 产品面）
    let mut ptt_down: Option<Instant> = None;
    // 眼取景（M42g→M47⑤）：Some = 取景中（常驻子进程 + 命中轮询）。音量+
    // 开/再按关，音量下关。帧由子进程逐张原子发布，这里只轮询 mtime 解码
    // ——命中 WIFI: 码直接连（扫码即指令，拉式——机器开着取景等的就是
    // 这个格式）。
    let mut eye: Option<EyeView> = None;
    // 通话子进程（刀5b）：Some = 通话中。期间音量键=挂断（mic 归
    // aginx-call 独占，PTT/屏上按住都不采集——撞上必抢 PCM）。
    let mut call: Option<CallView> = None;

    // 面法B：口令等待的心跳基准（真实流逝喂进状态机，超时由协议判）
    let mut last_tick = Instant::now();
    // 懒启动的本地 aginx-asr / aginx-tts 空闲 5 分钟后自动回收，避免长期空占 ~596MB 内存。
    const IDLE_LOCAL_VOICE_TTL: Duration = Duration::from_secs(300);
    let mut last_reap = Instant::now();

    loop {
        // ---- 热重载 /home/ui/voice.toml（用户改唤醒词或切回 PTT 秒级生效）----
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

        // ---- 定期回收空闲的懒启动本地 ASR/TTS 进程 ----
        if last_reap.elapsed() >= Duration::from_secs(30) {
            last_reap = Instant::now();
            let cfg = voice_cfg_watch.config();
            let has_cloud = !audio::CloudAsrConfig::resolve_chain(cfg).is_empty();
            let asr_ttl = if audio::should_warm_local_asr(cfg, has_cloud, audio::local_asr_ready()) {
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

        // 唤醒窗口过期回收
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

        // ---- 维持免手触连续监听生命周期（仅在空闲且非通话/非手动录音/非播报冷却期开启；
        // 有免费云端 ASR 或本地 aginx-asr 任意一个即可工作，无需强制安装本地识别模型）----
        let want_wake_cap = voice_cfg_watch.config().mode == wake::VoiceMode::Wake
            && audio::asr_backend_ready(voice_cfg_watch.config())
            && capturing.is_none()
            && call.is_none()
            && !screen_hold
            && !screen_dictate
            && !std::path::Path::new(face::HOLD_FILE).exists()
            && !std::path::Path::new(face::DICTATE_FILE).exists()
            && wake_resume_at.map_or(true, |t| Instant::now() >= t);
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

        // ---- PTT ----
        let wait_ms = if wake_cap.is_some() || screen_hold || screen_dictate || eye.is_some() {
            50
        } else {
            200
        };
        if let Some(p) = ptt.as_mut() {
            for ev in p.wait(wait_ms) {
                match ev {
                    ptt::PttEv::Down => {
                        // 取景中音量下 = 闭眼（吞掉本次按压周期：不开采集，
                        // 后续 Up 因 ptt_down 为空自然空走）
                        let had_eye = eye.is_some();
                        eye_shut(&mut vm, &mut eye);
                        if had_eye {
                            face::write(false);
                            continue;
                        }
                        // 通话中音量下 = 挂断（刀5b：章程裁决上/下皆可；
                        // mic 归 aginx-call，PTT 不采集——同吞周期法）
                        if call.is_some() {
                            call_hangup(&mut call);
                            face::write(false);
                            continue;
                        }
                        ptt_down = Some(Instant::now());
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
                                    face::write(false);
                                }
                                Err(e) => eprintln!("aginx-voice: cap start {e}"),
                            }
                        }
                    }
                    ptt::PttEv::Up => {
                        let short_tap = ptt_down
                            .take()
                            .is_some_and(|d| d.elapsed() < Duration::from_millis(300));
                        if short_tap {
                            // 短按不再减音量（enchilada 对话是按住屏幕； // D14-exempt
                            // 音量下短按会把 TTS 打到听不见）。采集弃掉。
                            if let Some(mut c) = capturing.take() {
                                let _ = c.kill();
                                let _ = c.wait();
                            }
                            face::write(false);
                            continue;
                        }
                        if let Some(mut c) = capturing.take() {
                            // 词尾冲刷：立即 kill 会截掉最后几百毫秒（snd-cap
                            // 缓冲 + 松手瞬间）。2026-09-04 收据：「连接无线
                            // 网络」只剩 0.96s，「络」被截，ASR 三连空串。
                            std::thread::sleep(Duration::from_millis(600));
                            let _ = c.kill();
                            let _ = c.wait();
                            if let Some(wav) = audio::capture_take() {
                                face::write(false);
                                sync_voice_state(voice_cfg_watch.config(), false, false, true, false);
                                match hear_with_cfg(&wav, voice_cfg_watch.config(), brain.as_ref(), false) {
                                    Ok(text) => {
                                        eprintln!("aginx-voice: heard {text:?}");
                                        // v4③：transcript 原子上脸——term
                                        // 无论此刻在结果面还是光标面，这一
                                        // 写把它拉回 prompt 面开打；应答由
                                        // run_outs 的 Say/Speak 换行。
                                        face::set_line(Some(&text));
                                        face::write(false);
                                        vm.set_phone_ui(face::phone_ui_active());
                                        let outs = vm.step(Ev::Heard(text));
                                        run_outs(&mut vm, outs, brain.as_ref(), &mut eye, &mut call);
                                    }
                                    Err(e) => {
                                        eprintln!("aginx-voice: asr {e}");
                                        miss_on_face();
                                    }
                                }
                            } else {
                                // 静音闸 / 过短：上脸「没听懂」，不出声。
                                miss_on_face();
                            }
                            wake_resume_at = Some(Instant::now() + Duration::from_millis(200));
                            sync_voice_state(voice_cfg_watch.config(), false, false, false, false);
                            // 尾部不得再写 face：run_outs 尾部 flush_pending
                            // 刚翻 result:true，此处写会亚 60ms 清旗，term
                            // 轮询永远看不见上升沿（v4⑥ 真人 PTT 首雷）。
                            // 新动作失效由 PTT Down(231)/闭眼(223) 开头写承担。
                        }
                    }
                    ptt::PttEv::VolUp => {
                        // M42g：音量+ = 眼开关（音量+10 的老义退役；一屏一键
                        // 一义，加音量走语音）。协议的 Act::Eye/EyeClose 走
                        // 同两个助手——键是手动挡，机器会自己睁眼/闭眼。
                        // 刀5b：通话中音量+ = 挂断（与音量下同一闸）。
                        if call.is_some() {
                            call_hangup(&mut call);
                            face::write(false);
                            continue;
                        }
                        if eye.is_some() {
                            eye_shut(&mut vm, &mut eye);
                        } else {
                            eye_start(&mut vm, &mut eye);
                        }
                        face::write(eye.is_some());
                    }
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(wait_ms as u64));
        }

        // 屏上按住说话（term 写 /run/aginx-voice/hold）。松手=提交，无短按音量。
        // 刀4：hold 文件内容=页靶（当前页卡路径；空=首页/新任务）。
        {
            let want = std::path::Path::new(face::HOLD_FILE).exists();
            if want && !screen_hold {
                screen_hold = true;
                face::clear_speak_request();
                pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
                wake_router.reset();
                // 通话中不采集（刀5b：mic 归 aginx-call；松手 take 空
                // 自然空走）。
                if capturing.is_none() && call.is_none() {
                    std::thread::sleep(Duration::from_millis(60));
                    match audio::capture_start() {
                        Ok(c) => {
                            capturing = Some(c);
                            eprintln!("aginx-voice: cap start");
                            face::set_line(None);
                            face::write(false);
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
                        face::write(false);
                        sync_voice_state(voice_cfg_watch.config(), false, false, true, false);
                        match hear_with_cfg(&wav, voice_cfg_watch.config(), brain.as_ref(), false) {
                            Ok(text) => {
                                eprintln!("aginx-voice: heard {text:?}");
                                face::set_line(Some(&text));
                                face::write(false);
                                vm.set_phone_ui(face::phone_ui_active());
                                let outs = vm.step(Ev::Heard(text));
                                run_outs(&mut vm, outs, brain.as_ref(), &mut eye, &mut call);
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

        // ---- 键盘内置语音听写（/run/aginx-voice/dictate -> /run/aginx-voice/dictated）----
        // 复用硅基流动/Groq/本地 ASR 管线，仅输出纯文本给键盘焦点，绝不触发白泽对话或 TTS。
        {
            let want_file = std::path::Path::new(face::DICTATE_FILE).exists();
            let timed_out = dictate_since
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(18));
            let want = want_file && !timed_out;
            if want && !screen_dictate && !screen_hold {
                screen_dictate = true;
                dictate_since = Some(Instant::now());
                face::clear_speak_request();
                face::clear_dictated();
                pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
                wake_router.reset();
                if capturing.is_none() && call.is_none() {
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

        // ---- 免手触唤醒流式片段处理（VAD 切出整句 → SenseVoice → 唤醒词路由）----
        if capturing.is_none() && call.is_none() && !screen_hold && !screen_dictate {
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
                // Standby uses fast local SenseVoice when installed (0 wasted cloud requests on TV/chatter);
                // Active (awake) OR local-less devices go straight to free Cloud ASR!
                let used_standby_local = !was_awake && audio::local_asr_ready();
                match hear_with_cfg(&wav, &cfg, brain.as_ref(), used_standby_local) {
                    Ok(raw_text) => {
                        let decision = wake_router.decide(&raw_text, Instant::now(), &cfg);
                        match decision {
                            wake::WakeDecision::WakeAck { wake_word } => {
                                eprintln!("aginx-voice: wake ack ({wake_word:?}) from {raw_text:?}");
                                // 先停 mic 再播「我在」（防 Pixel 5 aDSP 扬声器回环），播完再开启满额唤醒倒计时
                                pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
                                sync_voice_state(&cfg, true, false, false, false);
                                if cfg.auto_speak {
                                    std::thread::sleep(Duration::from_millis(80));
                                    say("我在", brain.as_ref());
                                }
                                wake_router.arm_awake(Instant::now(), cfg.awake_window_secs);
                                wake_resume_at = Some(Instant::now() + Duration::from_millis(240));
                                sync_voice_state(&cfg, true, false, false, false);
                            }
                            wake::WakeDecision::Command { text, woke_by } => {
                                // One-shot wake command detected locally -> upgrade accuracy with free Cloud ASR if configured!
                                let final_text = if used_standby_local && woke_by.is_some() {
                                    if let Some(cloud) = audio::CloudAsrConfig::resolve(&cfg) {
                                        sync_voice_state(&cfg, true, false, true, false);
                                        match audio::cloud_asr(&wav, &cloud, cfg.primary_wake_word()) {
                                            Ok(cloud_raw) => {
                                                let upgraded = wake::match_wake_prefix(&cloud_raw, &cfg)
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
                                                eprintln!("aginx-voice: cloud upgrade failed ({e}), keeping local");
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
                                face::write(false);
                                vm.set_phone_ui(face::phone_ui_active());
                                let outs = vm.step(Ev::Heard(final_text));
                                let will_speak = outs.iter().any(|o| matches!(o, Out::Speak(_)));
                                if will_speak {
                                    pause_wake_cap(&mut wake_cap, &mut wake_in_speech);
                                    sync_voice_state(&cfg, false, false, false, true);
                                    std::thread::sleep(Duration::from_millis(80));
                                }
                                run_outs(&mut vm, outs, brain.as_ref(), &mut eye, &mut call);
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

        // ---- Phone Shell TTS 回播请求（/run/aginx-voice/speak） ----
        if capturing.is_none() && call.is_none() && !screen_hold {
            if let Some(req) = face::take_speak_request() {
                let clean = clean_for_tts(&req);
                let cfg = voice_cfg_watch.config().clone();
                if !clean.is_empty() && cfg.auto_speak {
                    // 关键硬件约束（aDSP 放采回环）：播报前必停连续麦，播完冷静 320ms 再恢复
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
        }

        // ---- 眼取景（M47⑤：常驻子进程 + 命中轮询）----
        let mut eye_exit: Option<EyeExit> = None;
        if let Some(ev) = eye.as_mut() {
            if std::path::Path::new(face::EYE_CLOSE_FILE).exists() {
                let _ = std::fs::remove_file(face::EYE_CLOSE_FILE);
                eye_exit = Some(EyeExit::Dismissed);
            } else if capturing.is_some() {
                // 罕见赛跑：PTT 采集优先，帧轮询这轮让路（子进程继续跑）
            } else if ev.since.elapsed() >= Duration::from_secs(EYE_VIEW_SECS) {
                eye_exit = Some(EyeExit::GiveUp("没拍到码或文字，再按音量上重试。"));
            } else {
                // 子进程死掉（rc=3 连续 fence 超时 / 崩溃）→ 重生 ≤EYE_RETRIES
                match ev.child.try_wait() {
                    Ok(Some(st)) => {
                        eprintln!("aginx-voice: eye cam-shot exit {}", st.code().unwrap_or(-1));
                        if ev.retries >= EYE_RETRIES {
                            eye_exit = Some(EyeExit::GiveUp("相机反复掉线，取景关闭。"));
                        } else if eye_respawn(ev).is_err() {
                            eye_exit = Some(EyeExit::GiveUp("相机没起来，取景关闭。"));
                        }
                    }
                    Err(e) => {
                        eprintln!("aginx-voice: eye wait {e}");
                        eye_exit = Some(EyeExit::GiveUp("相机掉线，取景关闭。"));
                    }
                    Ok(None) => {
                        // 帧轮询：mtime 变 → 解码；停滞 → 卡帧自愈重生
                        let mtime = std::fs::metadata(face::EYE_JPG)
                            .and_then(|m| m.modified())
                            .ok();
                        match mtime {
                            Some(t) if Some(t) != ev.mtime => {
                                ev.mtime = Some(t);
                                ev.mtime_seen = Instant::now();
                                // 解码限频：帧 ~8fps 全要解的话 aginx-qr
                                // （100-300ms/次）吃满整个 loop 还耗编码
                                // CPU——2Hz 足够对准
                                if ev.last_qr.elapsed() >= Duration::from_millis(400) {
                                    ev.last_qr = Instant::now();
                                    if let Some(payloads) = eye_decode_qr() {
                                        eye_exit = Some(EyeExit::Hit(payloads));
                                    }
                                }
                                // OCR 同帧另一拍（09-10：音量+才是镜头识别
                                // ——取景器开着就是机器在看，对准文字照样
                                // 念）。节拍 3s：一发 ~0.9-1.7s，逐帧跑会
                                // 吃满大核抢取景编码。文字到手同码到手。
                                // AF 门控：扫描中（af.state=scan）歇拍——
                                // 散焦帧读字是乱字假命中，一命中就闭眼，
                                // 扫描被掐死（09-10 用户收据「很快就断了」）。
                                if eye_exit.is_none()
                                    && eye_af_ready()
                                    && ev.ocr_last.map_or(true, |t| {
                                        t.elapsed()
                                            >= Duration::from_secs(OCR_EYE_SPACING_SECS)
                                    })
                                {
                                    ev.ocr_last = Some(Instant::now());
                                    if let Some(lines) = eye_read_text() {
                                        eye_exit = Some(EyeExit::OcrHit(lines));
                                    }
                                }
                            }
                            _ => {
                                // mtime 没动（或首帧未落）超时 → 杀重生。首帧
                                // 预算放宽一倍（子进程冷启动 + 前 3 帧只统计）
                                let stuck = if ev.mtime.is_none() {
                                    2 * EYE_STUCK_SECS
                                } else {
                                    EYE_STUCK_SECS
                                };
                                if ev.mtime_seen.elapsed() >= Duration::from_secs(stuck) {
                                    if ev.retries >= EYE_RETRIES {
                                        eye_exit = Some(EyeExit::GiveUp("取景卡住了，取景关闭。"));
                                    } else {
                                        eprintln!("aginx-voice: eye stuck frame, respawn");
                                        let _ = eye_respawn(ev);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(exit) = eye_exit {
            if let Some(mut ev) = eye.take() {
                eye_stop(&mut ev.child);
            }
            face::write(false);
            match exit {
                EyeExit::Hit(payloads) => {
                    // 命中即自动走：配对码（超集，PairApply）/ WIFI: 码直连 /
                    // 文本码念前 40 字——拉式，码到手就用
                    let outs = vm.step(Ev::QrDone(Ok(payloads)));
                    run_outs(&mut vm, outs, brain.as_ref(), &mut eye, &mut call);
                }
                EyeExit::OcrHit(lines) => {
                    // 文字到手取景的活就干完了（#246 同律）：闭眼、上屏、念。
                    let outs = vm.step(Ev::OcrDone(Ok(lines)));
                    run_outs(&mut vm, outs, brain.as_ref(), &mut eye, &mut call);
                }
                EyeExit::GiveUp(msg) => {
                    let _ = vm.inject_say(msg);
                }
                EyeExit::Dismissed => {}
            }
        }

        // ---- 通话子进程（刀5b）：退出即分类终局回喂 ----
        if call.is_some() {
            let exited = call.as_mut().and_then(|cv| cv.child.try_wait().ok()).flatten().is_some();
            if exited {
                let mut cv = call.take().expect("call");
                let end = call_classify(&mut cv);
                face::write(false);
                let outs = vm.step(Ev::CallDone(end));
                run_outs(&mut vm, outs, brain.as_ref(), &mut eye, &mut call);
            }
        }

        // ---- #282 开机等网（5s 节拍非阻塞；行易主/窗口尽即静默退役） ----
        boot_net_tick(&mut boot_net);

        // ---- 口令等待心跳（面法B）：真实流逝喂进状态机 ----
        // run_outs 可能阻塞数秒（TTS/brain 往返）——喂真实 dt，等待按
        // 人间的钟作废。空等 = 空返回，无输出零成本。
        let now = Instant::now();
        let outs = vm.step(Ev::Tick(
            now.duration_since(last_tick).as_millis() as u32
        ));
        last_tick = now;
        if !outs.is_empty() {
            run_outs(&mut vm, outs, brain.as_ref(), &mut eye, &mut call);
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

/// 静音闸 / ASR 失败：只上脸；Phone Shell 在场时同步原子反馈，清掉「识别语音中…」。
fn miss_on_face() {
    face::set_line(Some("没听懂"));
    face::write(false);
    if face::phone_ui_active() {
        face::write_heard_error("没听清，请按住再说一次");
    }
}

/// 嘴：本地 aginx-tts 优先（独立于本地 ASR，卸掉本地识别模型也能正常播报），失败/缺件落 brain TTS。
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

/// 耳：方案 A（硅基流动免费 SenseVoiceSmall / Groq 免费 Whisper-v3-turbo / 自定义 OpenAI ASR）
/// 优先；未配置或断网时自动无缝降级到本地 `aginx-asr`（完全不装本地识别模型也能独立工作）。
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

/// 落地状态机输出。拉式语音：Say 只上脸（行已在 vm.lines 里，末尾统一
/// face::write），Speak 才走 TTS；Act → 执行并把结果喂回状态机。eye：
/// 眼取景所有权借用——Act::Eye/EyeClose 由协议出生（缺网自动睁眼、取消
/// 自动闭眼），VolUp/音量下走同两个助手。call：通话子进程所有权借用
/// （刀5b）——Act::Call spawn 后由主循环轮询。
#[allow(clippy::too_many_arguments)]
fn run_outs(
    vm: &mut Vm,
    outs: Vec<Out>,
    brain: Option<&audio::Brain>,
    eye: &mut Option<EyeView>,
    call: &mut Option<CallView>,
) {
    let mut followups: Vec<Ev> = Vec::new();
    for o in outs {
        match o {
            Out::Say(s) => {
                // v4：话术=光标面打字文本（屏幕对话）+ stderr 日志（真源）。
                // 脸不再序列化 lines 历史，终值即当前一行。
                eprintln!("aginx-voice: say {s}");
                face::set_line(Some(&s));
            }
            Out::Speak(s) => {
                eprintln!("aginx-voice: speak {s}");
                face::set_line(Some(&s));
                face::write(eye.is_some());
                say(&s, brain);
            }
            Out::Act(a) => match a {
                Act::NetConnect => {
                    // 机器干活：先看现状，再试记忆里的网，都不行才睁眼要码
                    face::write(eye.is_some());
                    followups.push(Ev::NetState(net_check()));
                }
                Act::Join { ssid, psk } => {
                    face::write(eye.is_some());
                    followups.push(Ev::JoinDone(join_wifi(&ssid, &psk)));
                }
                Act::PairApply { bundle } => {
                    face::write(eye.is_some());
                    let r = pair_apply(&bundle);
                    if r.is_ok() {
                        // v4: 剧场已退役——镜头先收（眼视图还占着面板），
                        // PairDone 就地喂（收尾句照常出声，Say 落 face）。
                        eye_shut(vm, eye);
                        let outs = vm.step(Ev::PairDone(r));
                        run_outs(vm, outs, brain, eye, call);
                    } else {
                        followups.push(Ev::PairDone(r));
                    }
                }
                Act::Eye => eye_start(vm, eye),
                Act::EyeClose => eye_shut(vm, eye),
                Act::QrScan => {
                    if eye.is_some() {
                        // M47⑤ 互斥门：取景轮询已在逐帧解，等命中即可——
                        // 这里另起 cam-shot 会撞 sensor
                        let _ = vm.inject_say("取景开着，对准码就行。");
                        continue;
                    }
                    face::write(false);
                    let r = scan_qr();
                    if let Err(e) = &r {
                        eprintln!("aginx-voice: qr {e}");
                    }
                    followups.push(Ev::QrDone(r));
                }
                Act::Ocr => {
                    // 09-10 盲拍退役：对准看不见是双栏收据失败根因（40-50cm
                    // 外整页文字 10px 级，det 不可读）。念读也走取景器——
                    // 眼开着就是机器在看：立即试一发不等 3s 节拍，没中交给
                    // 轮询续命；眼没开就开眼（连网同款拉式）。扫描中不试
                    // 立即一发（散焦帧=乱字假命中）——轮询等 focus 自己续。
                    if let Some(ev) = eye.as_mut() {
                        let _ = vm.inject_say("取景开着，对准文字就行。");
                        if eye_af_ready() {
                            ev.ocr_last = Some(Instant::now());
                            if let Some(lines) = eye_read_text() {
                                if let Some(mut ev) = eye.take() {
                                    eye_stop(&mut ev.child);
                                }
                                face::write(false);
                                followups.push(Ev::OcrDone(Ok(lines)));
                            }
                        }
                    } else {
                        eye_start(vm, eye);
                    }
                }
                Act::Status => {
                    // V5（09-10）：状态与其他 Say 同律——只上脸+日志，不出声；
                    // 要听跟「你说给我听」。这里原是全程序唯一一个 Say 还走
                    // TTS 的漏网口。
                    let o = vm.inject_say(&status_text());
                    if let Out::Say(s) = o {
                        eprintln!("aginx-voice: say {s}");
                        face::set_line(Some(&s));
                    }
                }
                Act::PowerExec { action } => {
                    // 面法B：确认话术已由 Speak 行播放（local_speak 阻塞——
                    // 放音走完才到这）。再留一拍让尾音落稳，然后交
                    // aginx-reboot（自己 sync）。daemon 不退出——随整机一起走。
                    // 日志只记动作，永不记口令。
                    std::thread::sleep(Duration::from_millis(1500));
                    let arg = match action {
                        PowerAction::Poweroff => "poweroff",
                        PowerAction::Reboot => "reboot",
                    };
                    eprintln!("aginx-voice: power exec {arg}");
                    let _ = Command::new("/usr/bin/aginx-reboot").arg(arg).spawn();
                }
                Act::Call { target } => {
                    // 刀5b 零脑直拨：查名录 → spawn 拨出腿。通话中的
                    // 结构性防御（PTT/屏上按住在通话中都进不来，这里
                    // 是万一）：报忙不开第二路。
                    face::write(eye.is_some());
                    if call.is_some() {
                        let _ = vm.inject_say("正在通话中。");
                        continue;
                    }
                    match call_lookup(&target) {
                        None => {
                            followups.push(Ev::CallDone(CallEnd::NoNumber { name: target }));
                        }
                        Some(uri) => match call_spawn(&uri) {
                            Ok((child, out)) => {
                                eprintln!("aginx-voice: call {target} -> {uri}");
                                *call = Some(CallView {
                                    child,
                                    out,
                                    target,
                                    since: Instant::now(),
                                });
                            }
                            Err(e) => {
                                eprintln!("aginx-voice: call {e}");
                                followups.push(Ev::CallDone(CallEnd::Failed));
                            }
                        },
                    }
                }
                Act::Chat(text) => {
                    face::write(eye.is_some());
                    // L3 Phone Shell 在场时，把自由语音直接交接给 aginx-term Phone Shell：
                    // 由 Phone Shell 走 /run/aginx-agent.sock 流式对话、工具进度展示、
                    // /home/ui/ 热重载，完成后通过 /run/aginx-voice/speak 回播 TTS。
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
                            "现在连不上母体。固定说法还在：连接无线网络，或扫码，或念一下。".to_string()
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
    // 例行刷脸只在无站立结果时做：tick 超时/纯 say 再入 run_outs 不得踩
    // 站立页（结果页不超时=产品线；v4⑥ 真人第二雷：live 几秒后必 teardown
    // 即此尾写所为）。失效只归新用户动作（PTT down/闭眼等显式 face::write）。
    if !face::result_standing() {
        face::write(eye.is_some());
    }
    for ev in followups {
        let outs = vm.step(ev);
        run_outs(vm, outs, brain, eye, call);
    }
    // v4⑥ 翻旗点（全程序唯一）：本回合若有 Chat 暂存了收尾，这里统一
    // 翻 result:true——在出口 face::write 清旗之后、followups 跑完之后。
    face::flush_pending();
}

