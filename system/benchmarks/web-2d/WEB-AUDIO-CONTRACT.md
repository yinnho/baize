# Baize ↔ Diting 低延迟宿主音频通道契约（v1 草案 · Wave 23 对接）

> **状态**：白泽宿主侧已完成全链路对接：无锁 SPSC / `SCM_RIGHTS` 零拷贝 `memfd_spsc` 共享环 + Linux ALSA UAPI 懒打开硬件输出（`system/crates/term/src/web_audio.rs`），以及 `diting-ui.sock` 控制/数据面（`audio_open` / `audio_block` / `audio_close`、生命周期自动回收、熄屏降权、`window.baize.webAudio*` 控音接口，见 `diting_ipc.rs` / `diting_host.rs` / `diting_rpc.rs`），端到端 IPC + 60 秒连续播放防爆音与 `<40ms` 延迟自测全绿。Diting 引擎侧按本契约发包即可直接出声。

---

## 1. 标准 PCM 帧格式（强约束）

| 参数 | 约定值 | 说明 |
|---|---|---|
| 采样率 | `48000 Hz` | 与 Pixel 5 / 高通 Q6DSP 及 macOS CoreAudio 原生硬件时钟一致，零二次重采样 |
| 采样格式 | `f32le`（交错立体声） | 范围 `[-1.0, 1.0]`，混音总线上软限幅防削波；ALSA 硬件边界自动转 `S16_LE` |
| 声道数 | `2`（L, R, L, R…） | 单声道源由引擎侧复制为双声道或标注 `channels: 1` |
| 块大小 | **固定 `20 ms` = `960 frames`（`1920 f32` = `7680 B`）** | 兼顾低延迟与抗抖动 |
| 端到端缓冲预算 | **`20 ms – 40 ms`**（环形缓冲上限 `4096 f32` ≈ `42.67 ms`） | 目标 `< 40 ms`，禁止累积秒级队列 |

---

## 2. 控制面与数据面协议（复用 `--ui-compositor` UDS）

### 2.1 控制消息（UDS NDJSON，引擎 → 宿主）

1. **打开会话音频流**（首次创建 `AudioContext` 或播放 `<audio>` 时触发）：
   ```json
   {
     "event": "audio_open",
     "session": "app-flappy",
     "sample_rate": 48000,
     "channels": 2,
     "format": "f32le",
     "block_frames": 960,
     "transport": "memfd_spsc"
   }
   ```
   - 推荐数据面传输（**零序列化、零拷贝**）：随 `audio_open` 通过 `SCM_RIGHTS` 传递 1 个共享 `memfd`（或 POSIX shm 路径），前 64 字节为原子控制头（`u32 head`, `u32 tail`, `u32 cap_samples`, `u32 flags`），后续紧跟 `4096 × f32` 环形缓冲区。
   - 兜底数据面（调试/低频）：若不支持 `memfd`，可直接通过 UDS 发送 `{"event":"audio_block","session":"app-flappy","pcm_b64":"..."}`。

2. **关闭会话音频流**（标签关闭或 `AudioContext.close()` 时触发）：
   ```json
   { "event": "audio_close", "session": "app-flappy" }
   ```
   宿主立即回收该 session 的环形缓冲与混音槽位。

### 2.2 宿主侧控音（白泽直接控制，无需引擎配合）
- `set_gain(session, 0.0..=1.0)`：平滑斜坡增益（32 帧 ≈ 0.67ms 防爆音）。
- `set_muted(session, bool)`：即时静音（0.67ms 淡出至 0）。
- `set_background(session, bool)`：切后台自动暂停（`BackgroundPolicy::Pause`）或降权至 15%（`BackgroundPolicy::Duck`）。
- **欠载防爆音（Underrun De-pop）**：缓冲区读空时将末采样在 32 帧内线性淡出到 `0.0`，杜绝咔哒爆音。
- **设备热插拔 / XRUN 自动恢复**：独立播放线程捕获 `ENODEV`/`EPIPE`/`ESTRPIPE` 后指数退避重连，不丢失已注册 session。
