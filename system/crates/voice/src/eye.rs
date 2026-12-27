//! Camera viewfinder (`aginx-cam-shot --forever`), QR scanner, and OCR reader for `aginx-voice`.

use std::process::Command;
use std::time::{Duration, Instant};

use crate::audio;
use crate::face;
use crate::protocol::Vm;

/// 眼取景总时长上限：超时闭眼（人对准之前机器不催，但也不能永远开着镜头）。
/// 45s（09-10 +15s）：AF 扫描（grace+settle+粗+细）吃掉前 ~13s，剩 ~30s
/// 才是合焦取景——30s 时代用户「很快就断了」的体感就是扫描没完窗口先尽。
pub(crate) const EYE_VIEW_SECS: u64 = 45;
/// M47⑤ 取景子进程重生预算：rc≠0（含 rc=3 连续 fence 超时）/ 卡帧 / 崩溃
/// 都杀掉重生，连败这么多次就闭眼报失败。
pub(crate) const EYE_RETRIES: u8 = 3;
/// 取景帧卡死判据：mtime 这么久不更新（首帧未落 = 子进程启动后这久还没
/// 文件）就杀掉重生。
pub(crate) const EYE_STUCK_SECS: u64 = 5;
/// 取景帧 OCR 节拍：ag-ocr 一发没字帧只付 det ~0.9s / 整页 ~1.7s，比
/// QR 重一个量级——3s 一拍把大核均摊压住，对准节奏也够快。窗口同
/// EYE_VIEW_SECS。
pub(crate) const OCR_EYE_SPACING_SECS: u64 = 3;


/// M47⑤ 眼取景常驻：一个 --forever cam-shot 子进程 + mtime 轮询。子进程
/// 自己原子发布 eye.jpg（tmp+rename），voice 不再逐帧起停相机——双会话
/// 撞 sensor 必翻车，相机就这一个持有者。
pub(crate) struct EyeView {
    pub(crate) child: std::process::Child,
    pub(crate) since: Instant,
    /// 最近一次看到的 eye.jpg mtime（None=还没见过帧）
    pub(crate) mtime: Option<std::time::SystemTime>,
    /// 上次 mtime 变化（或 spawn）时刻——卡帧自愈的基准
    pub(crate) mtime_seen: Instant,
    /// 上次发起 aginx-qr 解码时刻——解码限频（一次 100-300ms，逐帧跑把
    /// loop 吃满还抢 cam-shot 编码 CPU；2Hz 对人对准足够）
    pub(crate) last_qr: Instant,
    /// 上次发起 ag-ocr 识读时刻——节拍限频（None=本会话还没试过）
    pub(crate) ocr_last: Option<Instant>,
    pub(crate) retries: u8,
}


/// 眼取景一轮的退出决定（M47⑤）：命中 or 闭眼（带给人一句话）or 轻触静默关闭。
pub(crate) enum EyeExit {
    Hit(Vec<String>),
    OcrHit(Vec<String>),
    GiveUp(&'static str),
    Dismissed,
}

/// 杀掉旧子进程并在原 EyeView 里重生（retries+1、mtime 清零）。返回 Err
/// = spawn 失败——下一轮 try_wait 会再走重生/放弃路径，不用在这里叠状态。
pub(crate) fn eye_respawn(ev: &mut EyeView) -> Result<(), String> {
    eye_stop(&mut ev.child);
    ev.retries += 1;
    ev.mtime = None;
    ev.mtime_seen = Instant::now();
    ev.last_qr = Instant::now();
    ev.child = eye_spawn()?;
    Ok(())
}


/// 开眼（VolUp 与协议 Act::Eye 同一条路）。已开=守门话不双开——双会话
/// 撞 sensor 必翻车，相机就这一个持有者。
pub(crate) fn eye_start(vm: &mut Vm, eye: &mut Option<EyeView>) {
    if eye.is_some() {
        let _ = vm.inject_say("取景开着，对准码或文字。");
        return;
    }
    // 上一会话的 AF 状态与关闭请求是残影——新会话先清。
    let _ = std::fs::remove_file(face::AF_STATE);
    let _ = std::fs::remove_file(face::EYE_CLOSE_FILE);
    match eye_spawn() {
        Ok(child) => {
            *eye = Some(EyeView {
                child,
                since: Instant::now(),
                mtime: None,
                mtime_seen: Instant::now(),
                last_qr: Instant::now(),
                ocr_last: None,
                retries: 0,
            });
            let _ = vm.inject_say("取景中，对准码或文字。");
        }
        Err(e) => {
            eprintln!("aginx-voice: eye spawn {e}");
            let _ = vm.inject_say("相机没起来，再按一次重试。");
        }
    }
}

/// 闭眼（VolUp 再按、音量下、协议 Act::EyeClose=取消的落地点）。没开=空转。
pub(crate) fn eye_shut(vm: &mut Vm, eye: &mut Option<EyeView>) {
    if let Some(mut ev) = eye.take() {
        eye_stop(&mut ev.child);
        let _ = vm.inject_say("取景已关。");
    }
}


/// 拍照解 QR（M42b 眼分支）。尝试阶梯：默认曝光 ×3 → 慢模式+增益兜底。
///
/// 2026-09-04 设备收据定形：冷启动后头几次 cam-shot 调用整段是废片
/// （IOMMU/流会话热身——sweep 10 连拍第 3 发才中），同一轮内 --frames 3
/// 只是帧内曝光收敛，救不了会话级废片，所以要**多次调用**而不是多帧；
/// 慢门+gain8 档三连败（暗/糊），只配末位。每轮独立留档（aginx-voice-qrN.jpg），
/// 收据可逐轮复盘。cam-shot 挂死有预算（wait_limited kill）。
const QR_BUDGET_SECS: u32 = 15;

pub(crate) fn scan_qr() -> Result<Vec<String>, String> {
    let mut last_err = String::new();
    // (轮次从 1 计) — 第 4 轮才是慢门兜底
    for round in 1..=4u32 {
        let t0 = Instant::now();
        let qr_jpg = format!("/tmp/aginx-voice-qr{round}.jpg");
        let mut cmd = Command::new("/usr/bin/aginx-cam-shot");
        cmd.args(["--stream", "--rear", "--frames", "3", "--jpeg-gray"])
            .arg("--jpeg-out")
            .arg(&qr_jpg)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if round == 4 {
            // 末位兜底（机型参数 [quirks] qr_scan_args）：黑底白码贴纸、
            // 夜间的最后一搏（本机是慢门模式+模拟增益档）
            cmd.args(&hwd::load_or_exit().quirks.qr_scan_args);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("cam-shot spawn: {e}"))?;
        if let Err(e) = audio::wait_limited(&mut child, QR_BUDGET_SECS) {
            last_err = format!("cam-shot {e}");
            continue; // 挂死被 kill——按失败重试
        }
        if !child.wait().map(|s| s.success()).unwrap_or(false) {
            // 冷加载 IOMMU 间歇性失败是已知收据（M19c/M19b），直接重试
            last_err = "cam-shot rc!=0".into();
            continue;
        }
        // 解码（aginx-qr 进程，payload 一行一个）。output() 不带超时——解码
        // 是 <300ms 量级的纯计算，等待预算都在拍照那侧
        let dec = Command::new("/var/bin/aginx-qr").arg(&qr_jpg).output();
        match dec {
            Ok(out) if out.status.success() => {
                let payloads = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(str::to_string)
                    .collect::<Vec<_>>();
                if !payloads.is_empty() {
                    eprintln!(
                        "aginx-voice: qr round {round}, {:.1}s",
                        t0.elapsed().as_secs_f32()
                    );
                    return Ok(payloads);
                }
                last_err = "没找到二维码".into();
            }
            Ok(_) => last_err = "aginx-qr rc!=0".into(), // exit 1 = 没码，也重试
            Err(e) => last_err = format!("aginx-qr spawn: {e}"),
        }
    }
    Err(last_err)
}

/// M47⑤ 眼取景常驻子进程：--forever cam-shot，全屏竖帧原子发布（tmp+rename
/// 由 cam-shot 自己做）。**双产物**（M47⑤c）：--raw-out eye.raw 每帧出
/// RGB565（term 直读免解码，显示 ~12-15fps）；--jpeg-every-ms 500 把编码
/// （0.125s/帧@预览宽，实测 2026-09-05——8fps 天花板的全部根因）摊薄成
/// 慢车道副产物，只剩 QR 在读 eye.jpg（2Hz 限频正好对上）。--aspect 由
/// [panel] 拼出 = 整屏（2026-09-05 用户收据「界面要做成全屏」），term 侧
/// eye_box 同样出自 [panel]（launch.rs 测试读同一档案守着）——布局属性由
/// 本粘合层显式注入，不共享 crate。AEC 状态由 cam-shot 落
/// /run/aginx-cam/aec.state，下次开眼首帧即正常亮度。
///
/// argv 分层（D14）：粘合层固定加平台旗标（--stream --rear --forever
/// --aec --jpeg --jpeg-every-ms 500 + 两个输出落点 + --aspect）；机器尾
/// （rot/preview/vf-window/nr）整串来自 [quirks] eye_stream_args——换机型
/// 只改数据。
///
/// ⑤u 两个变化（A/B 2026-09-06）：取景关 NR、出片仍走全 look（全分辨率
/// demosaic+面积均值已结构性砍掉颗粒，整面空间 NR 在这之上纯付帧时）；
/// 子进程 stdout/stderr 不再进 null，落 /run/aginx-voice/cam.log（每次
/// 开眼截断一份）——真实会话第一次可见 aec 走线与 vf: 链路心跳。
///
/// ⑤v-1（2026-09-06，P2 探针已证）：曝光门减半参数（vf-window）也在
/// 机器尾里——aec_step 的 pending 门是 window+3 帧/步，收敛 ~1.9→~1.4s，
/// fps 无损（P2 实跑 498 帧正常）。
pub(crate) fn eye_spawn() -> Result<std::process::Child, String> {
    let p = hwd::load_or_exit();
    let aspect = format!("{}:{}", p.panel.width, p.panel.height);
    let mut cmd = Command::new("/usr/bin/aginx-cam-shot");
    cmd.args(["--stream", "--rear", "--forever", "--aec", "--jpeg"])
        .arg("--jpeg-every-ms")
        .arg("500")
        .args(&p.quirks.eye_stream_args)
        .arg("--aspect")
        .arg(&aspect)
        .arg("--jpeg-out")
        .arg(face::EYE_JPG)
        .arg("--af-state")
        .arg(face::AF_STATE)
        .arg("--raw-out")
        .arg("/run/aginx-voice/eye.raw");
    // ⑤u: 一个日志文件，开眼截断（tmpfs 限一次会话）；stderr 挂 stdout 的
    // dup——共享偏移，2>&1 语义。开不了就退回 null：观察不能弄死眼。
    let log = std::fs::File::create("/run/aginx-voice/cam.log").ok();
    cmd.stdout(log.as_ref().and_then(|f| f.try_clone().ok()).map_or_else(
        std::process::Stdio::null,
        std::process::Stdio::from,
    ));
    cmd.stderr(log.map_or_else(std::process::Stdio::null, std::process::Stdio::from));
    cmd.spawn().map_err(|e| format!("cam-shot spawn: {e}"))
}

/// 优雅停机（TERM-then-wait，2s 预算）：cam-shot --forever 的退出路径是
/// SIGTERM → STREAMOFF teardown + aec.state 落盘；超时才 SIGKILL（std 的
/// Child::kill() 只有 SIGKILL，所以先 libc::kill 发 TERM）。
pub(crate) fn eye_stop(child: &mut std::process::Child) {
    let pid = child.id() as i32;
    if unsafe { libc::kill(pid, libc::SIGTERM) } == 0 {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(_) => break,
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// 取景帧解 QR（aginx-qr 独立进程，100-300ms 纯计算，last_qr 限频 2Hz）。
/// 全屏裁法（2016×930 vs 旧 1530×1136）横 FOV -18%/纵 +32%，预览缩放
/// 720/930 反而比旧 720/1136 大 1.22×——M42b 甜点模块在预览里更大，
/// 仍在 quirc + Bradley 已证域（实测定终）。None = 没码/解码器不在——
/// 取景继续等下一帧。
pub(crate) fn eye_decode_qr() -> Option<Vec<String>> {
    let out = Command::new("/var/bin/aginx-qr")
        .arg(face::EYE_JPG)
        .output()
        .ok()?;
    if !out.status.success() {
        return None; // exit 1 = 没码，取景继续
    }
    let payloads: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    (!payloads.is_empty()).then_some(payloads)
}

/// AF 握手（cam-shot --af-state 落笔）：focus=终码已落 / fail=扫描中止 /
/// none=未武装 AF——三种都可读；scan 或文件缺位 = 镜头在扫（或子进程
/// 还没落笔），OCR 歇拍等焦。QR 不门控：配对收据全在 grace 窗的静息
/// 焦上，开眼即解是老节奏。
pub(crate) fn eye_af_ready() -> bool {
    std::fs::read_to_string(face::AF_STATE)
        .map(|s| {
            let t = s.trim_start();
            t.starts_with("focus") || t.starts_with("fail") || t.starts_with("none")
        })
        .unwrap_or(false)
}

/// 取景帧念字（ag-ocr 独立进程读 eye.jpg）。取景帧是 cam-shot 转正过的
/// 竖图（sensor 裁切 + rot90 出片），文字正立——`--rot 0` 钉死，auto 的
/// 90 首试在这白付一发 det。预算 8s：没字帧 det ~0.9s / 整页 ~1.7s，挂死
/// 才轮到 kill。None = 没字/引擎不在——取景继续等下一拍。
const OCR_EYE_BUDGET_SECS: u32 = 8;

pub(crate) fn eye_read_text() -> Option<Vec<String>> {
    use std::io::Read;
    let mut child = Command::new("/var/bin/aginx-ocr")
        .args(["--rot", "0"])
        .arg(face::EYE_JPG)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut buf = String::new();
    if let Some(mut so) = child.stdout.take() {
        let _ = so.read_to_string(&mut buf); // 输出 <64KB 管道缓冲，不会死锁
    }
    if audio::wait_limited(&mut child, OCR_EYE_BUDGET_SECS).is_err() {
        eprintln!("aginx-voice: ocr hung, killed");
        return None;
    }
    match child.wait().map(|st| st.code()).unwrap_or(None) {
        Some(0) => {
            let lines: Vec<String> = buf
                .lines()
                .map(|l| l.split('\t').next().unwrap_or("").to_string())
                .filter(|l| !l.is_empty())
                .collect();
            (!lines.is_empty()).then_some(lines)
        }
        Some(1) => None, // 没字：取景继续
        _ => {
            eprintln!("aginx-voice: ag-ocr rc=2");
            None
        }
    }
}

