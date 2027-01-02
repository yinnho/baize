# Porting `baize` to a New Phone or Board · 白泽支持机型与开放移植指南

> **没写过 Linux 驱动也完全可以！** 请直接看 [**《用 AI 一步步给旧手机装白泽》 (`PORT-WITH-AI.md`)**](PORT-WITH-AI.md)——里面准备好了可直接复制粘贴给 Claude Code / Codex / Cursor / Antigravity 的对话提示词，从「我的手机能不能刷」一直带你跑到亮屏出收据。

`baize` 遵循 **D14 宪法（「机型是数据，不是代码」）**：整个上层系统——原生 Agent 内核（`aginx-agent`）、纯 Rust DRM 手机壳（`aginx-term`）、`diting` 微应用引擎、建木 7 渠道中枢、离线中文拼音输入法与 `/home/ui/` 自造应用——**对任何具体机型零硬编码**。

给新手机或 ARM64 开发板适配白泽，**不需要改一行 `system/crates/` 代码，也不需要编译整套 Rust**：只需下载预编译好的通用平台包 `baize-platform-aarch64.tar.gz`，新增一个独立的 `system/devices/<codename>/` 目录并跑出 `baize-hwcheck` 真机收据即可。

---

## 1. 白泽支持与推荐机型清单（先看买哪台 / 适配哪台）

### A. 已真机认证在役（参考标杆）

| 机型 | 仓内代号 | SoC | 路线 (`boot_style`) | 当前认证档位 | 状态 |
|---|---|---|---|---|---|
| **Google Pixel 5** | [`redfin`](system/devices/redfin/) | 骁龙 765G (SM7250) | `vendor-boot` | **Tier 3 满配** | 真机长期在役（DRM + 触控 + 语音 + Turnip GPU + 裸机相机 + 蜂窝 + 太虚可选兼容舱） |
| **OnePlus 6** | [`enchilada`](system/devices/enchilada/) | 骁龙 845 (SDM845) | `pmos-ride` | **Tier 2** | 主线 `baize.service` 一步合包实机在役（DRM + 触控 + 音频 + Wi-Fi + 蜂窝） |
| **Xiaomi Mi 8** | [`dipper`](system/devices/dipper/) | 骁龙 845 (SDM845) | `pmos-ride` | **Tier 2** | 主线 `baize.service` 一步合包 + V4L2 4K 硬解实机在役 |
| **Panther X2 盒子** | [`panther-x2`](system/devices/panther-x2/) | RK3566 | `armbian-ride` | **Box Tier 1** | 无屏服务器盒长期在役（`panel=0×0` 自动切 Terminal Shell） |

### B. Nura（原 postmarketOS）`Community` ARM64 智能手机实查清单（首选 `pmos-ride`，1–2 天跑通）

> **数据真源**：以下状态直接对齐 [Nura Devices Wiki（原 postmarketOS）](https://wiki.nura.eco/wiki/Devices) 的 **`Community → Smartphones (aarch64)`** 实时列表（注：官方 `Main` 栏目前为 0 台，成熟主力机全在 `Community`；`Y`=完整可用、`P`=部分可用、`N`=暂不可用）。
> - `Touch` + `Screen` + `Wi-Fi` + `Battery` 可用 → 直接解锁白泽 **Tier 1**（90% 完整手机体验）；
> - 再叠加 `3D` + `Audio` → 解锁 **Tier 2**（语音 + `diting-gpu` 加速）。

#### ① 核心六项全绿（Touch / Screen / Wi-Fi / Battery / 3D / Audio 全 `Y`，最省心直冲 Tier 2+）

| 机型 | Nura / pmOS 代号 | 年份 | 触控 | 屏幕 | Wi-Fi | 电池 | 3D | 音频 | 相机 | 移动数据 | 通话 | 说明 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **一加 6T (OnePlus 6T)** | `oneplus-fajita` | 2018 | Y | Y | Y | Y | Y | Y | P | Y | P | **强烈首选**：SDM845 性能强、二手好买、同类 Rust 系统已证零内核补丁 |
| **SHIFT SHIFT6mq** | `shift-axolotl` | 2020 | Y | Y | Y | Y | Y | Y | P | Y | Y | SDM845 全能标杆 |
| **Purism Librem 5** | `purism-librem5` | 2020 | Y | Y | Y | Y | Y | Y | **Y** | Y | Y | 全表唯一相机为 `Y` 的原生 Linux 手机 |
| **PINE64 PinePhone** | `pine64-pinephone` | 2020 | Y | Y | Y | Y | Y | Y | P | Y | Y | 原生开源 Linux 手机 |
| **红米 Note 4 / 4X** | `xiaomi-mido` | 2017 | Y | Y | Y | Y | Y | Y | P | P | Y | 百元级超低成本练手神机 |
| **小米 A1 (Mi A1)** | `xiaomi-tissot` | 2017 | Y | Y | Y | Y | Y | Y | N | P | P | 原生 Android One，BL 极易解锁 |
| **Moto G5 Plus** | `motorola-potter` | 2017 | Y | Y | Y | Y | Y | Y | N | P | Y | 六项全 `Y` |

#### ② 主力热门高配机（二手存量大 / 屏幕续航更好，适合 Tier 1 → Tier 2）

| 机型 | Nura / pmOS 代号 | 年份 | 触控 | 屏幕 | Wi-Fi | 电池 | 3D | 音频 | 相机 | 移动数据 | 通话 | 说明 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **一加 6 (OnePlus 6)** | `oneplus-enchilada` | 2018 | Y | Y | P | Y | Y | Y | P | P | P | 仓内已有 [`enchilada`](system/devices/enchilada/) 雏形，SDM845 |
| **小米 9T / 红米 K20** | `xiaomi-davinci` | 2019 | Y | Y | Y | P | Y | P | P | Y | Y | SM7150 全面屏，Wi-Fi/3D/数据/通话全 `Y` |
| **小米 POCO X3 NFC** | `xiaomi-surya` | 2020 | Y | Y | Y | P | Y | P | N | Y | Y | SM7150 大电池，二手便宜 |
| **小米 CC9 Pro / Mi Note 10** | `xiaomi-tucana` | 2019 | Y | Y | Y | P | Y | P | N | Y | Y | SM7150 OLED 屏 |
| **小米 Note 10 Lite** | `xiaomi-toco` | 2020 | Y | Y | Y | P | Y | P | N | Y | Y | SM7150，同系主线 |
| **红米 Note 10 Pro** | `xiaomi-sweet` | 2021 | Y | Y | Y | P | Y | **N** | N | Y | Y | 较新机型，当前音频暂 `N`，适合先跑 **Tier 1** |
| **Google Pixel 3a** | `google-sargo` | 2019 | Y | Y | P | P | Y | P | P | Y | P | OLED 屏，BL 一键解锁 |
| **Google Pixel 3a XL** | `google-bonito` | 2019 | Y | Y | P | P | Y | P | P | Y | P | 同 Pixel 3a 主线 |
| **小米 POCO F1** | `xiaomi-beryllium` | 2018 | Y | P | P | P | Y | Y | P | P | P | SDM845 极客经典机（需注意屏幕面板批次） |
| **Fairphone 4** | `fairphone-fp4` | 2021 | Y | Y | P | P | Y | P | P | Y | P | 模块化、官方开源友好 |
| **PINE64 PinePhone Pro** | `pine64-pinephonepro` | 2021 | Y | Y | Y | P | Y | Y | P | Y | P | RK3399S 原生 Linux 手机 |

#### ③ 百元入门备用机（旧小米练手）

| 机型 | Nura / pmOS 代号 | 年份 | 触控 | 屏幕 | Wi-Fi | 电池 | 3D | 音频 | 相机 | 移动数据 | 通话 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| **红米 4 高配版** | `xiaomi-markw` | 2016 | Y | Y | Y | Y | Y | P | P | Y | Y |
| **红米 5 Plus** | `xiaomi-vince` | 2017 | Y | Y | Y | Y | Y | P | P | P | P |
| **红米 7** | `xiaomi-onclite` | 2019 | Y | Y | Y | N | Y | P | N | P | P |

> **未列入说明与避坑**：Nura `Community` 中另有 `samsung-starqltechn`（Wi-Fi=`N`）与 2014 年款 `samsung-coreprimevelte`（电池/3D/音频=`N`）暂不推荐用于白泽。严苛锁 Bootloader 的机型（华为/荣耀、美版三星、无解锁资格的新款小米/联发科）请直接绕开；刷机前务必到 [wiki.nura.eco/wiki/Devices](https://wiki.nura.eco/wiki/Devices) 复核最新状态。有其他机型想上，欢迎直接 [提交机型认领 Issue](https://github.com/yinnho/baize/issues/new?template=device_request.yml)。

---

## 2. 拿到上述任意一台手机，4 步跑起白泽（`pmos-ride` 标准流程）

> **懒人一键自动拉驱动合包**：不想手动去镜像站翻文件？可直接用仓库内置的 [`pack-pmos-image.sh`](system/scripts/pack-pmos-image.sh) 自动从 Nura 官方镜像站（`https://images.nura.eco/bpo/`）拉取对应机型的开源主线内核与驱动镜像、校验 SHA-256，并与白泽通用平台包合成一键刷机包 `baize-<机型>-v26.12.zip`（含 `flash-nura.sh` + `install-baize-over-ssh.sh`）：
> ```sh
> ./system/scripts/pack-pmos-image.sh --list-devices          # 实时列出 Nura 官方预构建机型
> ./system/scripts/pack-pmos-image.sh oneplus-fajita --dry-run # 预览拉取链接（不下载）
> ./system/scripts/pack-pmos-image.sh oneplus-fajita           # 拉驱动并打成一键刷机 zip
> ```
> **Pixel 5 (`redfin`) 玩家**可直接从 [GitHub Releases](https://github.com/yinnho/baize/releases) 下载官方满配一键刷机包 `baize-redfin-v*.zip`（已含驱动、Turnip GPU、`diting` 与完整手机壳，零私人密钥，解压 `GO=1 ./flash.sh` 即刷）。

### 第 1 步：先刷最轻量的 Nura / postmarketOS 镜像并连上 SSH
不需要装 Phosh / Plasma 图形桌面，只需要 postmarketOS 的主线内核 + 驱动 + SSH：
```sh
# 1. 备份手机数据并解锁 Bootloader（进入 fastboot）
# 2. 从 https://images.postmarketos.org/ 下载对应机型的 `console` 预构建镜像
#    （或用 pmbootstrap init 选该机型 + User interface 选 console 生成）
# 3. 按该机型 postmarketOS Wiki 页的 fastboot 命令刷入 boot + rootfs
# 4. 重启后插 USB 数据线，SSH 登录手机（默认地址 172.16.42.1）：
ssh user@172.16.42.1
```

### 第 2 步：在手机里实测 4 组硬件节点，填写 `device.toml`
**铁律：所有节点路径与分辨率必须从真机实读，严禁靠猜。**
```sh
# 在手机 SSH 中运行：
for d in /sys/class/drm/card*-*; do echo "$d: $(cat $d/status 2>/dev/null) $(head -n1 $d/modes 2>/dev/null)"; done
cat /proc/bus/input/devices
ls /sys/class/power_supply/
ls /sys/class/net/
cat /proc/asound/cards 2>/dev/null || true   # Tier 2 可选
```
在电脑上复制模板目录（`[device].name` 必须与 `<codename>` 目录名完全一致）：
```sh
cp -R system/devices/_template system/devices/<codename>
# 编辑 system/devices/<codename>/device.toml
# Tier 1 最小可用机只需填完 [device] / [panel] / [input.term] / [paths]
# [audio] / [camera] / [input.ptt] / [quirks] 等未启用段可全部留空不写

# 宿主机静态门禁自检：
system/scripts/check.sh lint
```

### 第 3 步：1 条命令叠加出白泽 rootfs，传进手机 `/baize`（零 Rust 编译）
```sh
# 3a. 获取通用平台包（二选一）：
#   方式 A（推荐，免编译）：从 GitHub Releases 下载 baize-platform-aarch64.tar.gz (+ .sha256)
#   方式 B（自行源码构建）：./system/scripts/pack-platform.sh --profile core

# 3b. 叠加你的机型 BSP，产出可启动 rootfs：
./system/scripts/pack-device.sh <codename> \
  --platform system/out/baize-platform-aarch64.tar.gz
#   可选参数：
#     --modules-dir  <dir>   按 devices/<codename>/modules.txt 注入 .ko
#     --firmware-dir <dir>   注入额外 /lib/firmware/
#     --diting       <bin>   注入 ARM64 diting 微应用引擎（自动生成 diting.toml）
#     --cam-bin      <bin>   注入 Tier 3 相机后端 (/usr/bin/aginx-cam-shot)

# 3c. 传到手机并解压到 /baize（不破坏原 postmarketOS 系统）：
scp system/out/baize-<codename>-rootfs.tar.gz user@172.16.42.1:/tmp/
ssh user@172.16.42.1 'sudo mkdir -p /baize && sudo tar -xzf /tmp/baize-*-rootfs.tar.gz -C /baize'
```

### 第 4 步：切入 `/baize/init` 启动（自带回退防变砖）& 跑收据提 PR
[`ride-init`](system/devices/_template/boot/ride-init) 会自动只读 bind-mount 宿主机 `/lib/modules` 与 `/lib/firmware`，并在 `exec chroot` 前做非破坏性预检——**任何一步异常都会立刻回退原 postmarketOS `/sbin/init`，永不丢 SSH、不会变砖**。

```sh
# 在手机 SSH 中追加内核参数 init=/baize/init 并更新引导：
echo 'init=/baize/init' | sudo tee /etc/kernel-cmdline.d/99-baize.conf
sudo postmarketos-mkinitfs
# （若机型使用 extlinux / systemd-boot，可检查 /boot/extlinux/extlinux.conf 或 loader entry 已带入 init=/baize/init）
sudo reboot
```
重启亮屏进入白泽后，做最后两件事：

1. **配置你自己的大模型与网络代理（BYOK · 1 分钟就能聊起来）**
   开源通用平台包里**不含任何私人 API Key**（`/etc/aginx/env` 默认仅含 `HOME=/home`）。白泽支持任意 **OpenAI 兼容接口**（DeepSeek、Kimi、MiniMax、小米 MiMo、硅基流动、通义千问、OpenRouter、OpenAI、局域网本地 Ollama 等），二选一配置即可：
   - **方式 A（手机桌面可视化，推荐）**：点开桌面内置的 **「设置 → 大模型设置」**，一键选提供商、填 API Key → 点 **「测试连接」** 绿灯通过 → 点 **「保存并生效」**（自动写入 `0600` `/etc/aginx/env` 并重启 `aginx-agent`）。如需访问境外大模型、GitHub 或终端内的 Claude Code / Codex / Grok，可在 **「设置 → 网络代理」** 一键配置 HTTP/SOCKS5 代理（国内大模型与局域网通过 `NO_PROXY` 自动直连）；同时支持 **「设置 → 系统更新 / 硬件自检」**。
   - **方式 B（SSH / 无屏盒子命令行）**：编辑设备上 `/etc/aginx/env`（`chmod 600`）并重启 `aginx-agent`：
     ```sh
     cat <<'EOF' >> /etc/aginx/env
     OPENAI_BASE_URL=https://api.deepseek.com/v1
     OPENAI_API_KEY=sk-你的密钥
     OPENAI_MODEL=deepseek-chat
     # 可选：免费硅基流动语音识别（不填则自动回退本地）
     # SILICONFLOW_API_KEY=sk-你的硅基流动密钥
     EOF
     chmod 600 /etc/aginx/env
     aginx-svc restart aginx-agent
     ```
     > 环境变量优先级为 `BAIZE_LLM_*` > `AGINXBRAIN_*` > `OPENAI_*`；自动识别 URL 末尾的 `/v1`/`/v4`，不会重复拼接 `/v1/v1`；局域网 Ollama（如 `http://192.168.1.10:11434/v1`）可留空 API Key。

2. **跑出真机硬件验收收据并提 PR**：
   ```sh
   /usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown
   ```
   把 `system/devices/<codename>/` + 这份完整收据（及 Tier 1 手机亮屏触控演示照片/短视频）提交 PR 即可合入主线！

> **只做前期摸底？** 也可以在原 postmarketOS SSH 里直接运行从 Releases 下载的独立单文件 `baize-hwcheck-aarch64`（约 750 KB，零依赖）：
> `/tmp/baize-hwcheck-aarch64 --profile /tmp/device.toml --markdown`

---

## 3. 分级交付标准（Tier 0 – Tier 3）

不需要一口气调通相机和蜂窝基带。**达到 Tier 1 即可提交 PR 合入主线，并跑起 90% 的白泽完整手机体验**（自研 DRM 桌面、建木 7 渠道、原生 Agent、语音文字交互、自造微应用、购物/抖音助手等）。

| 档位 | 名称 | 必需通过项（均由 `baize-hwcheck` 真机实测） | 可解锁体验 |
|---|---|---|---|
| **Tier 0** | 可启动 Linux | `device.toml` 校验通过 + Linux 内核启动 + 内存可读 + `adbd` / `dropbear` / `sshd` 控制面可达 | 远程终端调试与文件传输 |
| **Tier 1** | **白泽最小可用机（核心合并线）** | **手机**：DRM `/dev/dri/card0` 亮屏 + `evdev` 触控 & 电源键 + Wi-Fi 联网 + 电池电量可读<br>**无屏盒子**：`panel = 0×0` 自动切 Terminal Shell + 联网（Wi-Fi/以太网） | **手机形态完整可用**（桌面、输入法、建木 7 渠道、Agent、微应用）；无屏盒终端满血 |
| **Tier 2** | 多媒体与 GPU 加速 | Tier 1 全部 + **ALSA 录放音**（`/dev/snd/pcmC*`）+ **GPU/Vulkan 节点**（`/dev/dri/renderD128` 或 `/dev/kgsl-3d0` + Turnip/Vulkan ICD） | 语音对话、音频播放、`diting-gpu` 硬件光栅化与 DMA-BUF 零拷贝、流畅视频 |
| **Tier 3** | 满配手机 | Tier 2 全部 + **相机后端**（实现 `aginx-cam-shot` CLI 契约）+（可选）蜂窝基带（`rmnet*`/`wwan*`） | 拍照/扫码/视觉感知 + 移动数据联网 |

---

## 4. 四种接入路线对比（`boot_style`）

| 优先级 | `boot_style` | 适用硬件 | 预计周期 | 说明 |
|---|---|---|---|---|
| **① 首选** | **`pmos-ride`** | postmarketOS `Community` 主线手机（见第 1 节清单） | **1–2 天** | 直接复用主线内核、模块与固件树，标准 Linux 接口开箱即用 |
| **② 盒子** | **`armbian-ride`** | ARM64 开发板 / 电视盒 / 迷你主机（参考 [`panther-x2`](system/devices/panther-x2/)） | **半天** | 骑乘现有 Armbian，`/baize/init` 切入，`panel = 0×0` 自动跑 Terminal Shell |
| **③ 主线直刷** | **`raw-boot`** | 自编主线内核 `boot.img` 直读 `userdata` ext4（参考 [`enchilada`](system/devices/enchilada/)） | **2–4 天** | 不依赖 vendor ramdisk，适合定制主线内核镜像 |
| **④ 原厂硬核** | **`vendor-boot`** | 较新无主线内核的 Android 手机（参考 [`redfin`](system/devices/redfin/)） | **1–3 周** | 解包原厂 `vendor_boot`、按依赖序加载原厂 `.ko` 与固件 |

---

## 5. 硬件接口契约与红线（BSP Interface Contract）

只要底层满足下列标准 Linux 接口，上层白泽零改动自动接入：

1. **显示（Tier 1 手机必选）**：标准 Linux DRM/KMS（`/dev/dri/card0`，支持主平面扫描输出与 `XR24` 像素格式）。运行时分辨率以 DRM 枚举为真值，`device.toml [panel]` 提供非 DRM 消费者的参考尺寸与触控量程。
2. **触控与物理按键（Tier 1 手机必选）**：标准 Linux `evdev`（`/dev/input/event*`），触控支持多点触摸 `ABS_MT_POSITION_X/Y`，电源键上报标准 `KEY_POWER (116)`。
3. **网络（Tier 1 必选）**：标准 Linux `netdev`（如 `wlan0` / `eth0`），`/sys/class/net/<if>/operstate == up` 且存在 IPv4 默认路由。
4. **电量（Tier 1 手机推荐）**：标准 `power_supply` sysfs 目录（含 `capacity` 与 `status` 文件）；直流供电无屏盒子可留空 `power_supply = ""`。
5. **音频（Tier 2 可选）**：标准 ALSA PCM 节点（`/dev/snd/pcmC*D*c` 与 `/dev/snd/pcmC*D*p`），UCM 路由可在 `bringup/audio-bringup` 中初始化。
6. **GPU / Vulkan（Tier 2 可选）**：提供 `/dev/dri/renderD128`（主线 Freedreno/Panfrost）或 `/dev/kgsl-3d0` + Mesa Turnip Vulkan ICD，支持 `VK_EXT_external_memory_dma_buf` 即可解锁 `diting-gpu` + `aginx-term` 零拷贝合成。
7. **相机（Tier 3 可选）**：只需提供 `/usr/bin/aginx-cam-shot`（或 `/var/bin/aginx-cam-shot`）可执行后端即可——**不必像 `redfin` 一样手写高通裸机寄存器**，完全可以用 `libcamera` / `v4l2` / `ffmpeg` 写轻量包装脚本实现同等接口。
8. **PR 与版权红线**：
   - **严禁修改 `system/crates/` 中的机型逻辑**（CI 会强制执行 D14 零硬编码门禁）；
   - **严禁把原厂专有二进制 / 固件 / boot 镜像 / 真实设备串号提交进 Git**。所有本地提取的专有资产必须放在 `.local/device/<codename>/`（已 gitignore），并在 `boot/assets.md` 中写明提取步骤。

---

## 6. 真机验收收据样板（Pixel 5 · `redfin` 实测）

以下是 `baize-hwcheck --markdown` 在在役 Pixel 5 (`redfin`) 上实跑生成的参考收据：

### `baize-hwcheck` Hardware Receipt — `redfin` (Pixel 5)

- **Certified Tier**: `tier3` (declared: `tier3`, mode: `live`)
- **SoC / Kernel / Boot**: `sm7250` · `stock-4.19-redfin` (live: `4.19.278-g7b0944645172-ab10812814`) · `vendor-boot` · `aarch64`
- **Shell Mode**: `phone` (display=true, touch=true, audio=true, camera=true, battery=true)

| Tier | Check | Status | Detail |
|---|---|---|---|
| T0 | `profile.schema` | **PASS** | valid D14 profile (boot_style=vendor-boot, shell=phone, declared=tier3) |
| T0 | `t0.kernel` | **PASS** | arch=aarch64 kernel=4.19.278-g7b0944645172-ab10812814 |
| T0 | `t0.memory` | **PASS** | total=7461 MiB available=6312 MiB |
| T0 | `t0.control_plane` | **PASS** | dropbear, adbd, aginx-svcd |
| T1 | `t1.drm_display` | **PASS** | /dev/dri/card0 connected=card0-DSI-1 mode=1080x2340x60x60948cmd (profile=1080x2340) |
| T1 | `t1.touch` | **PASS** | /dev/input/event2 (sec_touchscreen) |
| T1 | `t1.power_key` | **PASS** | /dev/input/event1 (qpnp_pon) |
| T1 | `t1.network` | **PASS** | wlan0 operstate=up default_route=yes (all_up=["wlan0"]) |
| T1 | `t1.battery` | **PASS** | /sys/class/power_supply/battery capacity=73% status=Charging |
| T2 | `t2.audio` | **PASS** | capture=/dev/snd/pcmC0D0c playback=/dev/snd/pcmC0D0p rate=48000Hz cards=[0 [sm7250noextcode]: sm7250-noextcod - sm7250-noextcodec-snd-card] |
| T2 | `t2.gpu` | **PASS** | nodes=[/dev/kgsl-3d0,/dev/dri/renderD128,turnip-icd] diting=0.22.0@cabc529 |
| T3 | `t3.camera` | **PASS** | backend=/usr/bin/aginx-cam-shot sensor=imx481 v4l2=true |
| T3 | `t3.cellular` | **PASS** | rmnet_ipa0, radio-bringup |
