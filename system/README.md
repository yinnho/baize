# system/ — baize 纯 Rust 平台源码（骨）

三代 `baize` 原生单 Workspace（Rust 1.101 · Edition 2024 · resolver 3 · `aarch64-unknown-linux-musl` 静态交叉编译）。

## 目录布局

- `crates/` — 核心 Rust 工作区（33 个默认成员）：
  - `agent` (`aginx-agent`) — L1 原生 Agent 内核（UDS / ACP 双入口、多模型适配、记忆与工具沙箱）
  - `term` (`aginx-term`) — L3 硬件自适应壳（DRM/KMS + `evdev` 触控、`diting` 全面屏微应用宿主、V4L2 硬解与 DRM Atomic NV12 零拷贝播放器、原生离线 5 万词拼音输入法与 26 键键盘、VT100/Truecolor TUI 应用宿、电话/短信/建木/商店/太虚/相机/相册/文件核心宿主 RPC、异步 NEON JPEG 录屏）
  - `android` (`aginx-android`) — 「太虚」纯 Rust 极简安卓兼容舱运行时（PID/MNT/NET/IPC/UTS 命名空间、纯 Rust Netlink/Wayland 桥接、cgroup 冻结、ION/Turnip 加速、Kotlin `BaizeCapsule` 桥接）
  - `channels` (`aginx-channels`) — 全渠道扫码接入与纯出站长连接守护（`weixin` iLink、`wecom` 企业微信 SmartBot、`feishu` 飞书 WS v2 Protobuf、`dingtalk` 钉钉 Stream、建木 UDS 总线、太虚微信实时通知接收）
  - `gateway` (`aginx-gateway`)、`acp` (`baize-acp`)、`agc`、`relay` (`aginx-relay`)、`registry` (`baize-registry`) — `agent://` 强制 SSL/TLS 商号协议栈、双端把关网关、可选自建中继与根注册局/多 Alexa 黄页
  - `voice` (`aginx-voice`) — 免手触唤醒词、前端 DSP、云端/离线三级 ASR 容灾与 TTS
  - `common` (`baize-common`) — 共享类型、建木 `/home/jianmu/` 独立会话账本与多渠道描述符
  - `img` (`aginx-img`) — NEON 加速图片解码、缩略图裁剪与原生帧编码
  - `hwd` — D14 硬件档案单源解析（`/etc/aginx/device.toml`）与 `baize-hwcheck` 硬件体检
  - `router` (`aginx`)、`pkg` (`aginx-pkg`)、`update` (`aginx-update` A/B OTA)、`svc` (`aginx-svcd`/`aginx-svc`)、`sign`、`download`、`secret`、`api`、`wificonf`、`netgate`、`homemig`、`usage`、`fg`、`qr`、`mail`、`gzh`、`dy`、`shop`、`agio`、`aginxos-init`、`testkit`
- `rootfs/` — 极简 L0 根文件系统配方（kernel + init + svc + network + dropbear + pkg）。
- `scripts/` — 镜像与平台构建链（`pack-platform.sh` / `pack-device.sh` / `pack-redfin-zip.sh` / `pack-pmos-image.sh`）与架构门禁（`./scripts/check.sh lint`）。
- `devices/` — 机器即数据（D14）：每机型独立目录（`device.toml` / `modules.txt` / `boot/` 配方 / `cam/` 原生相机栈）。

## 公开边界（永不上架）

以下资产绝不进入公开仓库：vendor boot 二进制（本地位于 `.local/device/<codename>/`，再生方式见 `devices/<codename>/boot/assets.md`）、编译产物（`target/` / `out/` / `dist/`）、以及任何设备串号、私钥、口令或个人会话数据。

## 构建与校验

```sh
# 架构门禁（HOME-PHASE / PLATFORM-ROOT / CLI-ROUTER / aginx commands）
./scripts/check.sh lint

# 宿主机核心单测
cargo test -p baize-common -p channels -p aginx-term -p aginx-agent

# ARM64 musl 静态交叉编译（需 cargo-zigbuild）
cargo zigbuild --release --target aarch64-unknown-linux-musl -p channels -p aginx-term -p aginx-agent
```

License: Apache-2.0（同主仓）。
