# Porting `baize` to a New Phone or Board · 手机与硬件开放适配指南

`baize` follows **D14 ("Devices are Data, Not Code")**: the entire upper OS — native Agent kernel (`aginx-agent`), pure-Rust DRM Phone Shell (`aginx-term`), `diting` micro-app engine, Jianmu 5-channel hub, Chinese IME, and `/home/ui/` self-generating apps — has **zero machine-specific hardcodes**.

Porting `baize` to a new phone or ARM64 board requires **zero changes to `system/crates/`**: you only add a self-contained directory under `system/devices/<codename>/` and verify it with `baize-hwcheck`.

---

## 1. 分级交付标准（Tier 0 – Tier 3）

不需要一口气调通相机和蜂窝基带。**达到 Tier 1 即可提交 PR 合入主线，并跑起 90% 的白泽完整手机体验**（自研 DRM 桌面、建木微信/企微/飞书/钉钉、原生 Agent、语音文字交互、自造微应用、购物/抖音助手等）。

| 档位 | 名称 | 必需通过项（均由 `baize-hwcheck` 真机实测） | 可解锁体验 |
|---|---|---|---|
| **Tier 0** | 可启动 Linux | `device.toml` 校验通过 + Linux 内核启动 + 内存可读 + `adbd` / `dropbear` / `sshd` 控制面可达 | 远程终端调试与文件传输 |
| **Tier 1** | **白泽最小可用机（核心合并线）** | **手机**：DRM `/dev/dri/card0` 亮屏 + `evdev` 触控 & 电源键 + Wi-Fi 联网 + 电池电量可读<br>**无屏盒子**：`panel = 0×0` 自动切 Terminal Shell + 联网（Wi-Fi/以太网） | **手机形态完整可用**（桌面、输入法、建木 5 渠道、Agent、微应用）；无屏盒终端满血 |
| **Tier 2** | 多媒体与 GPU 加速 | Tier 1 全部 + **ALSA 录放音**（`/dev/snd/pcmC*`）+ **GPU/Vulkan 节点**（`/dev/dri/renderD128` 或 `/dev/kgsl-3d0` + Turnip/Vulkan ICD） | 语音对话、音频播放、`diting-gpu` 硬件光栅化与 DMA-BUF 零拷贝、流畅视频 |
| **Tier 3** | 满配手机 | Tier 2 全部 + **相机后端**（实现 `aginx-cam-shot` CLI 契约）+（可选）蜂窝基带（`rmnet*`/`wwan*`） | 拍照/扫码/视觉感知 + 移动数据联网 |

> **可选能力原则**：Tier 1 机型的 `device.toml` **无需填写** `[audio]`、`[camera]`、`[input.ptt]`、`[quirks]`、`[affinity]`、`[adb]`——未填写即表示该硬件尚未启用，`hwd` 会安全按 Tier 1 放行，不会强退。

---

## 2. 推荐接入路线（按难度从低到高）

| 优先级 | `boot_style` | 适用硬件 | 难度 | 说明 |
|---|---|---|---|---|
| **① 首选** | **`pmos-ride`** | **postmarketOS / Linux Mainline 支持的手机**（如一加 6 `enchilada`、小米 Poco F1 `beryllium`、Pixel 3a `sargo`、一加 6T `fajita` 等上百款机型） | **低（1–2 天）** | 直接复用 postmarketOS 主线内核、模块与固件树，DRM / 触控 / Wi-Fi / ALSA / Turnip / `libcamera` 均已是标准 Linux 接口，几乎不用手写驱动 |
| **② 盒子** | **`armbian-ride`** | ARM64 开发板 / 电视盒 / 迷你主机（参考 `system/devices/panther-x2/`） | **低（半天）** | 骑乘现有 Armbian 启动链（`/init` 切入），`panel = 0×0` 自动以 Terminal Shell 运行 |
| **③ 主线直刷** | **`raw-boot`** | 自编主线内核 `boot.img` 直读 `userdata` ext4（参考 `system/devices/enchilada/`） | **中** | 不依赖 vendor ramdisk，适合定制主线内核镜像 |
| **④ 原厂硬核** | **`vendor-boot`** | 较新无主线内核的 Android 手机（参考 `system/devices/redfin/`） | **高（1–3 周）** | 解包原厂 `vendor_boot`、按依赖序加载原厂 `.ko` 与固件，适合深度定制或悬赏攻主力机型 |

---

## 3. 硬件接口契约（BSP Interface Contract）

只要底层满足下列标准 Linux 接口，上层白泽零改动自动接入：

1. **显示（Tier 1 手机必选）**：标准 Linux DRM/KMS（`/dev/dri/card0`，支持主平面扫描输出与 `XR24` 像素格式）。运行时分辨率以 DRM 枚举为真值，`device.toml [panel]` 提供非 DRM 消费者的参考尺寸与触控量程。
2. **触控与物理按键（Tier 1 手机必选）**：标准 Linux `evdev`（`/dev/input/event*`），触控支持多点触摸 `ABS_MT_POSITION_X/Y`，电源键上报标准 `KEY_POWER (116)`。
3. **网络（Tier 1 必选）**：标准 Linux `netdev`（如 `wlan0` / `eth0`），`/sys/class/net/<if>/operstate == up` 且存在 IPv4 默认路由。
4. **电量（Tier 1 手机推荐）**：标准 `power_supply` sysfs 目录（含 `capacity` 与 `status` 文件）；直流供电无屏盒子可留空 `power_supply = ""`。
5. **音频（Tier 2 可选）**：标准 ALSA PCM 节点（`/dev/snd/pcmC*D*c` 与 `/dev/snd/pcmC*D*p`），UCM 路由可在 `bringup/audio-bringup` 中初始化。
6. **GPU / Vulkan（Tier 2 可选）**：提供 `/dev/dri/renderD128`（主线 Freedreno/Panfrost）或 `/dev/kgsl-3d0` + Mesa Turnip Vulkan ICD，支持 `VK_EXT_external_memory_dma_buf` 即可解锁 `diting-gpu` + `aginx-term` 零拷贝合成。
7. **相机（Tier 3 可选）**：只需在 `/usr/bin/aginx-cam-shot` 或 `/var/bin/aginx-cam-shot` 提供可执行后端即可——**不必像 `redfin` 一样手写高通裸机寄存器**，完全可以用 `libcamera` / `v4l2` / `ffmpeg` 写轻量包装脚本实现同等接口。
8. **法律与版权红线**：**严禁把原厂专有二进制/固件/boot 镜像/设备真机串号提交进 Git**。所有本地提取的专有资产必须放在 `.local/device/<codename>/`（已 gitignore），并在 `boot/assets.md` 中写明可复现提取步骤。

---

## 4. 五步完成新机型移植（人类与 AI Agent 通用）

### 第 1 步：复制模板目录
```sh
cp -R system/devices/_template system/devices/<codename>
```
确保 `[device].name` 与目录名 `<codename>` **完全一致**（小写字母、数字、`-` 或 `_`）。

### 第 2 步：在目标机实测探针，填写 `device.toml`
**铁律：所有节点路径与分辨率必须从真机实读，严禁靠猜。**
```sh
# 1. DRM 连接器与真实分辨率
for d in /sys/class/drm/card*-*; do echo "$d: $(cat $d/status 2>/dev/null) $(head -n1 $d/modes 2>/dev/null)"; done

# 2. 触控屏与按键 evdev 节点
cat /proc/bus/input/devices

# 3. 电池 sysfs 节点
ls /sys/class/power_supply/

# 4. 网络接口与声卡（Tier 2）
ls /sys/class/net/
cat /proc/asound/cards 2>/dev/null || true
```

### 第 3 步：宿主机静态门禁自检
```sh
# 校验全部机型 device.toml schema 与目录一致
cd system
cargo run -p hwd --bin baize-hwcheck -- --all-devices devices

# 运行 D14 零硬编码门禁与平台根检查
./scripts/check.sh lint
cargo test -p hwd
```

### 第 4 步：打包并部署到目标机（无需编译整套 Rust！）

`baize` 已将**平台通用包**与**机型 BSP 叠加层**完全解耦（零 `.local/` 依赖）：

```sh
# 4a. 获取通用平台包（二选一）：
#   方式 A（推荐，零 Rust 编译）：从 GitHub Releases 下载 baize-platform-aarch64.tar.gz (+ .sha256)
#   方式 B（自行从源码编译）：
./system/scripts/pack-platform.sh --profile core
#   产出：system/out/baize-platform-aarch64.tar.gz（含全部核心 Rust/C 静态二进制 + /usr/bin/baize-hwcheck）

# 4b. 将你的机型 BSP 叠加出可启动整机 rootfs：
./system/scripts/pack-device.sh <codename> \
  --platform system/out/baize-platform-aarch64.tar.gz
#   可选参数：
#     --modules-dir  <dir>   按 devices/<codename>/modules.txt 注入内核 .ko
#     --firmware-dir <dir>   注入 /lib/firmware/
#     --diting       <bin>   注入 ARM64 diting 引擎并自动生成 /var/lib/aginx/units/diting.toml
#     --cam-bin      <bin>   注入 Tier 3 相机后端 (/usr/bin/aginx-cam-shot)
#   产出：system/out/baize-<codename>-rootfs.tar.gz
```

**`pmos-ride` / `armbian-ride` 机型上机三步**（自带防变砖兜底，任何异常自动回退宿主机 `/sbin/init`）：
```sh
# 在目标机（postmarketOS / Armbian）上执行：
mkdir -p /baize && tar -xzf baize-<codename>-rootfs.tar.gz -C /baize

# 用 init=/baize/init 引导（ride-init 会自动只读挂载宿主机 /lib/modules 与 /lib/firmware，
# 并在 exec chroot 前先非破坏性预检 /sbin/init，失败即秒退回原系统 SSH）

# 启动进入白泽后，跑出真机硬件验收收据：
/usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown
```

如仅想先在原系统（如 postmarketOS/SSH/ADB 调试环境）跑 `baize-hwcheck` 摸底硬件，也可直接下载 Release 的 `baize-hwcheck-aarch64` 或单编：
```sh
cd system && cargo zigbuild --release --target aarch64-unknown-linux-musl -p hwd --bin baize-hwcheck
# 推到目标机后运行（支持 --markdown 与 --json）：
/tmp/baize-hwcheck --profile /tmp/device.toml --markdown
```

### 第 5 步：提交 PR
每个新机型 PR 必须包含：
1. `system/devices/<codename>/`（含 `device.toml`、`modules.txt`、`boot/assets.md` 及必要的 `bringup/` 脚本）；
2. **绝不修改 `system/crates/` 中的机型逻辑**（CI 会强制跑 D14 grep 门禁）；
3. PR 描述里贴上真机跑出的 **`baize-hwcheck --markdown` 完整收据**（以及 Tier 1 手机的亮屏触控演示视频/照片）。

---

## 5. 真机验收收据样板（Pixel 5 · `redfin` 实测）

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

---

## 6. 当前机型支持矩阵（欢迎认领新机！）

| 机型代号 | 设备型号 | SoC | 路线 (`boot_style`) | 当前认证档位 | 状态 |
|---|---|---|---|---|---|
| `redfin` | Google Pixel 5 | SM7250 | `vendor-boot` | **Tier 3** | 真机长期在役（参考标杆） |
| `panther-x2` | Panther X2 盒子 | RK3566 | `armbian-ride` | **Box Tier 1** | 无屏服务器盒在役 |
| `enchilada` | OnePlus 6 | SDM845 | `raw-boot` / `pmos-ride` | WIP | 已有主线探针与 `device.toml`，欢迎继续完善 |
| *欢迎认领* | Poco F1 (`beryllium`) / Pixel 3a (`sargo`) / OnePlus 6T (`fajita`) / Pixel 6–8 / 树莓派等 | — | `pmos-ride` / `armbian-ride` / `vendor-boot` | — | 直接按本指南提 PR，附 `baize-hwcheck` 收据 |
