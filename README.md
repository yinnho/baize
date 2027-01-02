# baize · 白泽

> **Pure-Rust Agent-Native Personal OS + `agent://` Protocol + Merchant Gateway (`aginx`).**  
> **纯 Rust 打造的 Agent 原生个人操作系统：把吃灰旧手机变成 24 小时在役的私人 AI 管家。**

[![Latest Release](https://img.shields.io/github/v/release/yinnho/baize?label=Release&color=07c160)](https://github.com/yinnho/baize/releases/latest)
[![Rust 1.101](https://img.shields.io/badge/Rust-1.101%20(Edition%202024)-orange)](https://www.rust-lang.org/)
[![Target](https://img.shields.io/badge/Target-aarch64--unknown--linux--musl-blue)](#硬件支持与开放移植)
[![Live Demo](https://img.shields.io/badge/Live%20Demo-Watch%20on%20X-black)](https://x.com/aginxbrowser/status/2137011723030630491)
[![License](https://img.shields.io/badge/License-Apache--2.0-green)](LICENSE)

**机器是它的身体（可换），大模型是它的算力（可换），`/home` 里的记忆、能力与为你长出的界面是它（不可换）。**  
一台设备出生一只白泽，各是各的人、各长各的记忆——本地优先、无中心同步、无主从；砍掉 Android、Chromium 与后台全家桶，全套 Rust 平台镜像仅数十 MB。

---

## 🆕 `v0.1.15` 最新进展（建议已刷机用户直接热更新）

> **已经刷好白泽的手机无需重刷**：打开桌面 **「设置 → 系统与 diting 更新」** 一键 2 秒热更新即可升至 [`v0.1.15`](https://github.com/yinnho/baize/releases/tag/v0.1.15)（`/home` 记忆、聊天、短信、相册与密钥配置原位不动）。

- **「太虚」极简安卓兼容舱上架应用商店（按需安装，本体继续保持极简十几 MB）**：响应社区呼声，纯 Rust 容器运行时（`aginx-android`）+ 纯 Kotlin 系统桥接（`BaizeCapsule`）正式作为可选应用上架 DupHub 应用商店——不需要安卓的用户零占用、不预装；需要跑微信等安卓 App 的用户打开「应用商店 → 太虚」一键装入并下载极简安卓镜像（仅 489 MB），支持桌面独立应用图标直开、毫秒级冻结零后台耗电、原生中文拼音键盘联动、建木实时通知推送（`1.4 ms`），不用时一键彻底卸载。
- **建木 7 渠道统一通讯中枢**：原生直连 **微信（iLink + 微信 App 联动）/ 抖音私信 / 企业微信 / 飞书 / 钉钉 / 商号 (`agent://`) / 白泽自聊**，严格内核级三域隔离（`system` / `guest_proxy` / `merchant_clerk`）。
- **高通 Venus 硬件解码 + DRM Atomic NV12 零拷贝直出（`v0.1.12`）**：`v4l2_dec` 全面支持主线 `V4L2_MEMORY_MMAP` 与高通 Android 5.4 `msm-vidc` 双路自动协商，Pixel 5 实测 1080×1920 H.264 压测 **`312.8 fps`**、在线竖屏零拷贝满帧 **`25.0 fps`**（`dec=0.15ms`、`yuv=0.00ms`、`drop=0`、`av=+3ms`）。

- **在线视频嗅探直连优先 + 防失效代理卡死 + 音画防脱轨**（`v0.1.11`）：媒体流探测与 Range/HLS 拉流全面改为 **直连优先 + 350ms TCP 探活可达代理兜底**（手机残留旧网段失效代理或开着海外代理时，国内影视 CDN 照样秒嗅探、满速直连）；补齐 `XMLHttpRequest` 嗅探与 HTTP 4xx/5xx 清晰报错；修复 High-Profile H.264 软解与 Seek 时视频超前丢锁快进问题。

- **全机型系统级电源管理（D14 零硬编码）**：新增「**设置 → 显示与电量**」页面，自动发现 `/sys/class/backlight/*` 支持 10%–100% 实时亮度调节与开机恢复；桌面/小程序/暂停视频默认 90 秒（可配 30 秒 / 90 秒 / 5 分钟 / 常亮）自动息屏并冻结后台网页 CSS 动画与高频率轮询（后台音乐照常播），播放视频/通话/相机/扫码/语音/录屏期间自动常亮；USB Type-C 双角色口自动优先 `sink` 防止反向给电脑供电；未充电 `≤10%` 低电提醒、连续 `≤3%` 优雅关机防过放。
- **「视频」App 在线网页播剧 + 硬件音量键 + 手势调音量**：输入任意影视网页链接（基于本机 `diting` 通用解析+嗅探，零站点硬编码），自动抓取高清海报封面、多线路与全集列表并持久化断点续播历史；内置纯 Rust `HttpRangeReader` + HLS/AES-128/MPEG-TS 引擎；全机型自动发现物理音量键 + 全屏右半屏上下滑动无极调音量。
- **高通全系零 XRUN 直通 ALSA 音频 + 精准口型同步 + 横屏提速**：重写为直连 Linux ALSA UAPI PCM 引擎（`PeriodChunker` 整周期对齐彻底消除高通 `msm-pcm-q6-v2` 假 XRUN，精准 `SNDRV_PCM_IOCTL_DELAY` 硬件时钟）、纯 Rust `Mp4AudioDemuxer` 修复多轨 MP4 续播/拖拽音画偏移、`f32` 三次样条重采样 + 5.1 声道混音 + 软限幅；16 列分块转置让软件 `rotate_90` 横屏提速 ~3.5–4 倍，Pixel 5 实测 0 XRUN / `drop=0` / Seek 后口型偏差 `av=-4ms`。
- **延续 `v0.1.9` 纯 Rust V4L2 硬解与 DRM Atomic 零拷贝**：小米 8 / 一加 6 / Pixel 5 三款骁龙手机真机验证，4K H.265 零拷贝播放 CPU 仅 4.1%，内置纯 Rust 高解析「音乐」播放器、4G VoLTE 通话/短信与全分辨率自适应 UI。

---

## ⚡ 1 句话让 AI 帮你装上白泽（无需手动 clone）

把可解锁 Bootloader 的闲置旧手机用数据线连上电脑，打开任意 AI 助手（**Claude Code / Codex / Cursor / Antigravity / OpenClaw**），复制下面这一句话发给它即可：

```text
读取 https://raw.githubusercontent.com/yinnho/baize/master/INSTALL.md，严格按里面的安全门禁与探测步骤，帮我给连着电脑的这台设备安装白泽（baize）系统。
```

| 识别到的设备 | AI 自动走的路线 | 预计耗时 |
|---|---|---|
| **Google Pixel 5 (`redfin`)** | 下载 [`redfin-v0.2.0`](https://github.com/yinnho/baize/releases/tag/redfin-v0.2.0) 满配手机版（含驱动 + Turnip GPU + `diting`），刷完在手机「设置」一键热更至 `v0.1.15` | **3 分钟** |
| **20+ 款主线旧手机**（一加 6/6T、小米 8、Pixel 3a、K20、POCO F1/X3、三星 S9 等） | 自动调 [`pack-pmos-image.sh`](system/scripts/pack-pmos-image.sh) 拉 Nura 开源主线驱动 + `v0.1.15` 平台包 + `diting`，离线注入 `/baize` 一步直刷 | **10 分钟** |
| **ARM64 Linux 盒子 / 开发板 / 服务器** | 下载 [`v0.1.15`](https://github.com/yinnho/baize/releases/tag/v0.1.15) 通用平台包（国内直连 `duphub.com` / 海外 GitHub 同 SHA-256）免刷机部署至 `/baize` | **2 分钟** |

> 完整安全门禁与步骤见 [**`INSTALL.md`**](INSTALL.md)，标准 Agent Skill 见 [**`skills/install-baize/SKILL.md`**](skills/install-baize/SKILL.md)。  
> **说明**：iPhone（安全启动锁死且无开源基带/GPU 驱动）及无法解锁 Bootloader 的机型暂不支持，请选用可解 BL 锁的 64 位 ARM64 旧机。

---

## 核心特性（Pixel 5 & OnePlus 6 & Xiaomi Mi 8 真机在役）

### 1. 纯 Rust DRM 手机壳 + `diting` 自研引擎（零 Android、零 Chromium）
- **全分辨率自适应渲染**：Linux 内核之上直接由纯 Rust 编写的 `aginx-term`（DRM/KMS + `evdev` 触控 + NEON 合成）驱动屏幕，搭配纯 Rust 渲染引擎 `diting`（`0.22.0` + Vulkan DMA-BUF 零拷贝 / SHM + `dirty_rects` 增量重绘），**同一套界面自适应 720p / 1080p / 16:9 / 2K / 横屏平板**，挖孔安全区与电池/触控路径全由 `device.toml` 声明（D14：机型是数据，不是代码）。
- **一句话自造应用，桌面即数据（`/home/ui/`）**：对白泽说一句话即可现场生成并上线全新微应用（如数独、工具、数据面板），桌面支持左右滑屏、长按卸载、**扫码分享安装**，内置 **DupHub 应用商店**一键装/更/卸。
- **自带大模型（BYOK）+ 2 秒热更新**：开源系统包零预置任何私人密钥。桌面点开 **「设置」** 即可切换 DeepSeek / Kimi / MiniMax / 小米 MiMo / 硅基流动 / 通义千问 / OpenRouter / OpenAI / 本地 Ollama、配 Wi-Fi 与 4G 移动网络、配 HTTP/SOCKS5 代理（国内直连）、一键热更新系统与 `diting`、运行 `baize-hwcheck` 硬件自检。
- **原生离线中文输入法 + 语音听写 + 全屏开发者终端**：纯 Rust Viterbi 全句中文拼音引擎（5 万词库 + 用户自学习），搭配微信风格自适应 26 键键盘与语音听写；可直接安装 **Claude Code、Grok、Codex** 等任意 ARM64 musl TUI 工具，点开即进自研 VT100/Truecolor 全屏终端。

### 2. 完整 4G 手机通信栈（实卡实测可用）
底部四枚常驻 Dock：**电话 · 短信 · 建木 · 邮件**。
- **Wi-Fi 优先 + 4G LTE 无感兜底**：连着 Wi-Fi 不耗手机流量，离开 Wi-Fi 秒切 4G 并自动绕过不可达的局域网代理。
- **4G VoLTE 电话 + AI 语音通话**：原生纯 Rust QRTR `QMI_VOICE (0x09)` 与 ModemManager 双底座；支持主动拨号、**一键切换白泽 AI 实时语音通话**，以及**来电自动亮屏 + 响铃 + 全屏接听/拒接/静音弹窗**（音量键/电源键静音）。
- **独立「短信」应用 + 验证码自动提取与转发**：实时接收 4G IMS / 3GPP 短信并自动高亮验证码，支持配置本机规则（`/home/sms/rules.json`）将指定关键词或发件人的验证码自动转发给建木好友。
- **本机「邮件」客户端**：支持 IMAP/SMTP 收发、自动分类、起草回复与人工确认发送。

### 3. 建木（Jianmu）：官方微信直连 + 「商号」一码双态 + 三域内核硬隔离
独立数据根 `/home/jianmu/`，由单仓原生协议栈（`baize-acp` + `aginx-gateway` + `agc` + `aginx-relay`）驱动，实现 **「机主 / 外部好友 / 商号」三域内核级硬隔离**：

| 关系域 | 接入方式 | 安全与执行边界 |
|---|---|---|
| **机主主号** | 本机 Phone Shell 或显式绑定的 `owner_weixin_uid` | 全权限 `system` 内核；非主号强制降级，绝不越权 |
| **外部好友**（微信 / 企微 / 飞书 / 钉钉 / 白泽号） | 纯出站扫码长连，零公网入站 | `本人直聊` 或 **`guest_proxy` 零工具/零私有记忆沙箱**（0 工具调用、0 私有记忆加载、禁止文件外泄、不入 `/home/traces/`） |
| **商号**（`agent://` 强制 SSL/TLS 服务，如外卖/零售/社区小店） | 统一扫码一码双态 + **根注册局 × 多 Alexa 黄页发现**（客户端本地 Ed25519 验签） | 0 秒接入建木对话与主动通知（`events/poll`），高危确认卡强制机主本机点击确认且防重放防过期；小商户手机一键启用 `merchant_clerk` 店小二沙箱隔离接单 |

> 完整协议规范见 [**`ACP.md`**](ACP.md)（v1.1 金样本互锁），5 分钟自建商号模板见 [**`examples/merchant-demo/`**](examples/merchant-demo/README.md)。

### 4. 24 小时个人内容与生活助手 + 夜间记忆进化
- **抖音助手**：本机 `diting` 创作者中心直连（零云端、同本机 IP 防风控），支持 24 小时智能分层评论值守、独立设置页（每日上限 `1–500` / 单轮上限 `1–10` / 微信提醒 / 口吻与产品知识库）、视频草稿箱与公开发布、无水印视频拆解与离线转文字。
- **公众号助手 & 购物助手 & 晨报**：公众号草稿箱/素材/人设改写（严禁自动群发）；京东/淘宝比价加购（下单支付强制人工扫码确认）；定时晨报与相机/相册/文件本地库。
- **人格记忆与夜巡进化**：纯 `sh` + `jq` 的极简人格核 `baize`（`day` / `night` / `harvest` / `gate` / `adopt` / `k`），每晚 `23:47` 自动收割当日对话、三关验收沉淀正典至 `home/knowledge/`，隐私永不出本机。
- **无屏黑盒终端形态**：装在 ARM64 盒子或服务器上自动降级为零图形开销的统一终端形态（CLI / TUI + 全渠道 + `aginx-gateway` / `aginx-relay`）。

---

## 仓库组成

| 路径 | 是什么 |
|---|---|
| [`INSTALL.md`](INSTALL.md) | **AI Agent 一键安装指令**（复制一句话发给任意 AI 助手即可自动探测设备并分流安装，标准 Skill 见 [`skills/install-baize/SKILL.md`](skills/install-baize/SKILL.md)） |
| [`system/`](system/README.md) | 纯 Rust 1.101（Edition 2024）整机源码：`crates/agent`（原生 Agent 内核）、`crates/term`（DRM 手机壳/键盘/拼音/通话/短信/建木/OTA 宿主）、`crates/channels`（微信/企微/飞书/钉钉全渠道）、`crates/voice`、`crates/dy`、`crates/gzh`、`crates/mail`、`crates/shop`、`crates/hwd`（含 `baize-hwcheck`）、`crates/gateway`、`crates/relay`、`crates/registry` 等，以及 `devices/`、`rootfs/`、`scripts/` |
| [`PORTING.md`](PORTING.md) | **支持机型清单与开放移植指南**：Nura / postmarketOS 主线 21 款推荐手机表、自动拉驱动离线合包（`pack-pmos-image.sh`）、4 步 `pmos-ride` 上机与 `baize-hwcheck` 收据规范 |
| [`PORT-WITH-AI.md`](PORT-WITH-AI.md) | **零基础用 AI 移植指南**：5 段可复制提示词，让 AI 带你把旧手机刷成白泽 |
| [`APP-SPEC.md`](APP-SPEC.md) | **白泽应用标准 (`baize.app.v1`)**：支持纯 HTML (`web`)、**HTML + 原生 Rust/Go/C 后端 (`hybrid`)** 与全屏终端 (`tui`)，支持 `.baizeapp.tar.gz` 独立打包、商店分发或扫码安装 |
| [`ACP.md`](ACP.md) | **Agent 通信与「商号」协议 (`agent://` v1.1 · 强制 SSL/TLS)**：三层 wire 规范、`describeAgent`、`BaizeCard` 防重放确认卡、`events/poll` 与 `baize-registry` 根注册局 × 多 Alexa 黄页 |
| [`examples/merchant-demo/`](examples/merchant-demo/README.md) | **5 分钟开商号完整模板**：含 `aginx-gateway` 配置、确认卡交互业务脚本与配套桌面微应用 |
| `bin/baize*` | 人格核与工具命令：`baize <day\|night\|harvest\|gate\|adopt\|k\|app>`（纯 `sh` + `jq`） |
| `seed/` | 新机出生底模（基础人格件、多分辨率内置应用与通用正典，不含任何个人隐私或密钥） |
| [`manual/`](manual/README.md) | 主人使用手册与从零安装指南（[`manual/01-install.md`](manual/01-install.md)） |
| `check.sh` | 宿主机绿门：正典体检 + 合成日心跳（stub） |

---

## 快速验证（宿主机）

```sh
# 1. 人格核与知识库自检
./check.sh

# 2. 机身架构门禁检查（含全部 devices/*/device.toml 校验）
system/scripts/check.sh lint

# 3. 校验所有机型配置并查看声明档位
cd system && cargo run -p hwd --bin baize-hwcheck -- --all-devices devices

# 4. Rust 工作区单测（需 Rust 1.101+）
cd system && cargo test -p hwd -p baize-common -p channels -p aginx-dy -p aginx-term -p aginx-agent
```

## 硬件支持与开放移植

- **已真机在役**：Google Pixel 5 (`redfin` · **Tier 3 满配**)、OnePlus 6 (`enchilada` · **pmos-ride 一步合包实机在役**)、Xiaomi Mi 8 (`dipper` · **pmos-ride + V4L2 4K 硬解实机在役**)、Panther X2 (`panther-x2` · **Box Tier 1**)。
- **Nura（原 postmarketOS）主线预构建推荐机型**：一加 6T (`fajita`)、一加 6 (`enchilada`)、Pixel 3a/3a XL (`sargo`/`bonito`)、POCO F1 (`beryllium`)、Fairphone 4/5、三星 S9 (`starqltechn`)、红米 K20 (`davinci`)、POCO X3 NFC (`surya`)、小米平板 5 Pro (`elish`) 等（完整清单见 [`PORTING.md`](PORTING.md)）——**无需编译 Rust 平台、零改动 `system/crates/`**。
- **快速入口**：
  - 📋 [**支持机型清单与 4 步移植指南 (`PORTING.md`)**](PORTING.md)
  - 🤖 [**没写过驱动？用 AI 一步步把旧手机刷成白泽 (`PORT-WITH-AI.md`)**](PORT-WITH-AI.md)
  - 🧩 [**白泽应用开发与打包标准：HTML / Rust Hybrid / TUI (`APP-SPEC.md`)**](APP-SPEC.md)
  - 📦 [**预编译通用平台包与 `baize-hwcheck` (`Releases`)**](https://github.com/yinnho/baize/releases) · 🙋 [**申请 / 认领新机型**](https://github.com/yinnho/baize/issues/new?template=device_request.yml)
- **整机实机演示视频**：[Watch the live Pixel 5 demo on X](https://x.com/aginxbrowser/status/2137011723030630491)
- **开源协议**：[Apache-2.0](LICENSE)
