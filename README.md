# baize · 白泽

> **Pure-Rust Agent-Native Personal OS + `agent://` Protocol + Merchant Gateway (`aginx`).**  
> **纯 Rust 打造的 Agent 原生个人操作系统：端 OS + `agent://` 协议栈 + 双端 `aginx` 把关网关 + 「商号」一码双态生态。**

[![Rust 1.101](https://img.shields.io/badge/Rust-1.101%20(Edition%202024)-orange)](https://www.rust-lang.org/)
[![Target](https://img.shields.io/badge/Target-aarch64--unknown--linux--musl-blue)](#硬件与形态)
[![Live Demo](https://img.shields.io/badge/Live%20Demo-Watch%20on%20X-black)](https://x.com/aginxbrowser/status/2137011723030630491)
[![License](https://img.shields.io/badge/License-Apache--2.0-green)](LICENSE)

**机器是它的身体（可换），大模型是它的算力（可换），`/home` 里的记忆、能力与为你长出的界面是它（不可换）。**  
一台设备出生一只白泽，各是各的人、各长各的记忆——本地优先、无中心同步、无主从。

---

## ⚡ 1 句话让 AI 帮你装上白泽（无需手动 clone）

把闲置旧手机插上电脑，打开任意 AI 助手（**Claude Code / Codex / Cursor / Antigravity / OpenClaw**），复制下面这一句话发给它：

```text
读取 https://raw.githubusercontent.com/yinnho/baize/master/INSTALL.md，严格按里面的安全门禁与探测步骤，帮我给连着电脑的这台设备安装白泽（baize）系统。
```

| 识别到的设备 | AI 自动走的路线 | 耗时 |
|---|---|---|
| **Google Pixel 5 (`redfin`)** | 直接下载 [`redfin-v0.2.0`](https://github.com/yinnho/baize/releases/tag/redfin-v0.2.0) 满配手机版（含驱动 + Turnip GPU + `diting`）并校验刷入 | **3 分钟** |
| **20+ 款主线旧手机**（一加 6/6T、Pixel 3a、K20、POCO F1/X3 等） | 自动调 [`pack-pmos-image.sh`](system/scripts/pack-pmos-image.sh) 拉 Nura 开源驱动 + 平台包合包并刷入（失败自动回退） | **10 分钟** |
| **ARM64 Linux 盒子 / 开发板 / 服务器** | 下载 [`v0.1.7`](https://github.com/yinnho/baize/releases/tag/v0.1.7) 通用平台包免刷机部署至 `/baize` | **2 分钟** |

> 完整 Agent 指令见 [**`INSTALL.md`**](INSTALL.md)，标准 Agent Skill 见 [**`skills/install-baize/SKILL.md`**](skills/install-baize/SKILL.md)。

---

## 核心特性（Pixel 5 实机在役）

### 1. 手机原生形态：纯 Rust DRM 合成壳 + `diting` 引擎
- **零 Android、零桌面环境**：Linux 内核之上直接由纯 Rust 编写的 `aginx-term`（DRM/KMS + `evdev` 触控 + NEON 渲染）驱动整块 `1080×2340` OLED 屏，搭配纯 Rust 渲染引擎 `diting`（`0.22.0` + Mesa Freedreno Turnip Adreno 620 Vulkan DMA-BUF 零拷贝）实现全面屏 Web 微应用宿主与 `dirty_rects` 增量合成。
- **一句话自造应用，桌面即数据（`/home/ui/`）**：对白泽说一句话即可现场生成并上线全新微应用（如数独、飞车、个人工具），桌面像真实手机一样左右滑屏、点击打开、长按卸载、**扫码分享安装**。
- **内置硬件原生应用**：
  - **设置（BYOK 大模型 / 语音 / 网络代理 / 系统更新 / 硬件自检）**：开源系统包零预置密钥，在手机桌面点开「设置」即可一键切换 DeepSeek / Kimi / MiniMax / 小米 MiMo / 硅基流动 / 通义千问 / OpenRouter / OpenAI / 局域网 Ollama 并实测连通性、配置 HTTP/SOCKS5 系统代理（国内接口自动直连）、检查 GitHub Releases 与 A/B 签名 OTA 更新、一键运行 `baize-hwcheck`。
  - **相机 / 相册 / 文件**：自研 Pixel 5 裸机相机栈（后摄 IMX363 30fps + Sobel Tenengrad 自动对焦/点按对焦 + 超广角 + 前置镜像自拍），独立 `/home/photos/` 与 `/home/files/`。
  - **原生离线中文输入法 + 语音听写**：纯 Rust Viterbi 全句中文拼音引擎（内置 5 万词库 + 用户自学习词库），搭配微信风格 26 键键盘与一键语音听写（支持硅基流动 / Groq / 本地离线三级容灾）。
- **原生运行任意 ARM64 musl / TUI 工具**：可直接安装 **Claude Code、Grok、Codex** 或任意 `aarch64-unknown-linux-musl` CLI 程序，桌面生成原生图标，点开即进自研 VT100/Truecolor 全屏终端（自带系统输入法与外网 SOCKS5 代理注入）。

### 2. 建木（Jianmu）：全渠道通信 + 「商号」一码双态 + 内核级三层硬隔离
手机内置通信应用 **建木**（独立数据根 `/home/jianmu/`，按聊天对象严格隔离消息与图文，绝不污染系统相册与文件库），由单仓原生协议栈（`baize-acp` + `aginx-gateway` + `agc` + `aginx-relay`）驱动，实现 **「机主 / 外部好友 / 商号」三域内核级硬隔离**：

| 关系域 | 接入方式 | 安全与执行边界 |
|---|---|---|
| **机主主号** | 本机 Phone Shell 或显式绑定的 `owner_weixin_uid` | 全权限 `system` 内核；废除字母序猜主号，非主号强制降级 |
| **外部好友**（微信 / 企微 / 飞书 / 钉钉 / 白泽号） | 纯出站扫码长连，零公网入站 | `本人直聊` 或 **`guest_proxy` 零工具/零私有记忆内核沙箱**（0 工具调用、0 私有记忆加载、禁止 `[FILE:...]` 外泄、不写入 `/home/traces/`） |
| **商号**（`agent://` 强制 SSL/TLS 服务，如外卖/零售/社区小店） | 统一扫码一码双态 + **根注册局 × 多 Alexa 黄页发现**（客户端本地 Ed25519 验签，审核员无法乱加假店） | **一码双态 + 零抽成接单**：0 秒接入建木对话/主动通知（`events/poll`），可由机主白泽（`merchant_directory_search` / `jianmu_merchant_call`）脱敏寻店比价备单，高危确认卡强制机主本机点击确认且防重放防过期；小商户手机一键启用 `merchant_clerk` 店小二沙箱隔离接单 |

> 完整协议规范见 [**`ACP.md`**](ACP.md)（v1.1 金样本互锁），5 分钟自建商号参考模板见 [**`examples/merchant-demo/`**](examples/merchant-demo/README.md)。

### 3. 完整移动通信栈（Pixel 5 真机实测）+ 黑盒终端形态
- **独立 4G LTE 蜂窝数据 + IMS 短信 + 电话底座**：纯 Rust 原生 QMI/QRTR 栈驱动移动流量、IMS 收发短信（「短信」独立桌面应用 + 用户可控 `/home/sms/rules.json` 规则转发引擎）与底部 4 固定 Dock（电话 · 短信 · 建木 · 邮件）。
- **无屏设备 / 服务器**：自动降级为零图形开销的统一终端形态（CLI / TUI + 全渠道 + `aginx-gateway` 公网/中继接入），同一仓库亦可直接编译部署公网商号网关与自建 `aginx-relay`。
- **人格记忆与夜巡进化**：纯 `sh` + `jq` 的极简人格核 `baize`（`day` / `night` / `harvest` / `gate` / `adopt` / `k`），每晚 `23:47` 自动收割当日对话、三关验收沉淀正典至 `home/knowledge/`，数据与隐私永不出本机。

---

## 仓库组成

| 路径 | 是什么 |
|---|---|
| [`INSTALL.md`](INSTALL.md) | **AI Agent 一键安装指令**（复制一句话发给任意 AI 助手即可自动识别设备并分流安装，标准 Skill 见 [`skills/install-baize/SKILL.md`](skills/install-baize/SKILL.md)） |
| [`system/`](system/README.md) | 纯 Rust 1.101（Edition 2024）整机源码：`crates/agent`（原生 Agent 内核）、`crates/term`（DRM 手机壳/键盘/拼音/建木宿主/录屏）、`crates/channels`（微信/企微/飞书/钉钉全渠道）、`crates/voice`（唤醒/ASR/TTS）、`crates/common`、`crates/img`、`crates/hwd`（含 `baize-hwcheck` 硬件验收工具）、`crates/pkg`、`crates/update` 等，以及 `devices/`、`rootfs/`、`scripts/` |
| [`PORTING.md`](PORTING.md) | **白泽支持机型清单与开放移植指南**：postmarketOS 主线推荐手机表、自动拉驱动合包（`pack-pmos-image.sh`）、4 步 `pmos-ride` 上机与 `baize-hwcheck` 收据规范 |
| [`PORT-WITH-AI.md`](PORT-WITH-AI.md) | **零基础用 AI 移植指南**：5 段可复制提示词，让 Claude Code / Codex / Cursor / Antigravity 带你把旧手机刷成白泽 |
| [`APP-SPEC.md`](APP-SPEC.md) | **白泽应用标准 (`baize.app.v1`)**：支持纯 HTML (`web`)、**HTML + 原生 Rust/Go/C 后端 (`hybrid`)** 与全屏终端 (`tui`)，通过 `.baizeapp.tar.gz` 独立打包、命令行或扫码安装 |
| [`ACP.md`](ACP.md) | **Agent 通信与「商号」协议 (`agent://` v1.1 · 强制 SSL/TLS)**：三层 wire 规范、统一 `agent://` 强制 TLS、`describeAgent` 名片、`auto_approve_agents` 安全锁、`BaizeCard` 防重放确认卡、`events/poll` 与 **`baize-registry` 根注册局 × 多 Alexa 策展黄页**（与 Rust 金样本互锁） |
| [`examples/merchant-demo/`](examples/merchant-demo/README.md) | **5 分钟开商号完整模板**：含 `aginx-gateway` 配置、处理 `BAIZE_CARD_ACTION` 与主动推送的业务脚本、以及配套 `baize.app.v1` 桌面微应用 |
| `bin/baize*` | 人格核与工具命令：`baize <day\|night\|harvest\|gate\|adopt\|k\|app>`（纯 `sh` + `jq`） |
| `seed/` | 新机出生底模（基础人格件与通用正典，不含任何个人隐私或密钥） |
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
cd system && cargo test -p hwd -p baize-common -p channels -p aginx-term -p aginx-agent
```

## 硬件与开放驱动适配

- **已真机在役**：Google Pixel 5 (`redfin` · **Tier 3 满配**)、Panther X2 (`panther-x2` · **Box Tier 1**)。
- **Nura（原 postmarketOS）主线推荐适配（1–2 天跑通 `pmos-ride`）**：核心六项全绿的一加 6T (`fajita`)、SHIFT6mq、Librem 5、红米 Note 4X (`mido`)、小米 A1 (`tissot`)，以及热门高配一加 6 (`enchilada`)、红米 K20 / 小米 9T (`davinci`)、POCO X3 NFC (`surya`)、红米 Note 10 Pro (`sweet`)、Pixel 3a/3a XL (`sargo`/`bonito`)、POCO F1 (`beryllium`)、Fairphone 4 等（完整 21 款实时表见 [`PORTING.md`](PORTING.md)）——**无需编译 Rust 平台、零改动 `system/crates/`**。
- **快速入口**：
  - 📋 [**支持机型清单与 4 步移植指南 (`PORTING.md`)**](PORTING.md)
  - 🤖 [**没写过驱动？用 AI 一步步把旧手机刷成白泽 (`PORT-WITH-AI.md`)**](PORT-WITH-AI.md)
  - 🧩 [**白泽应用开发与打包标准：HTML / Rust Hybrid / TUI (`APP-SPEC.md`)**](APP-SPEC.md)
  - 📦 [**预编译通用平台包与 `baize-hwcheck` (`Releases`)**](https://github.com/yinnho/baize/releases) · 🙋 [**申请 / 认领新机型**](https://github.com/yinnho/baize/issues/new?template=device_request.yml)
- **整机实机演示视频**：[Watch the live Pixel 5 demo on X](https://x.com/aginxbrowser/status/2137011723030630491)
- **开源协议**：[Apache-2.0](LICENSE)
