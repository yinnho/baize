# ugglite — Xiaomi Redmi Note 5A（白泽设备适配）

Redmi Note 5A（代号 `ugglite`，Qualcomm MSM8917 / Snapdragon 425，ARM64）在主线
postmarketOS 内核 `7.1.3-msm89x7` + lk2nd 上运行白泽（baize v0.1.12）的完整设备适配资料。

## 硬件实测

| 项目 | 实测值 |
|---|---|
| SoC / 架构 | Qualcomm MSM8917 (Snapdragon 425) · aarch64 |
| 内核 / 启动 | `7.1.3-msm89x7` · `pmos-ride`（lk2nd 启动） |
| 屏幕 | DSI `card0-DSI-1`，720×1280 |
| 触控 / 电源键 | Goodix 电容触摸屏（`event3`），经 `navd` 转发为 `/dev/input/navtouch`；电源键 `event0` (`pm8941_pwrkey`) |
| Wi-Fi | `wlan0`（`qcom_wcnss_pil` + `wcn36xx`） |
| 电池 | `bq27426-0`（`bq27xxx_battery_i2c` + `bq256xx_charger`） |
| GPU | `/dev/dri/renderD128`，`diting` 0.22.0 |
| 音频 | `card0` `xiaomi-ugg`，`pcmC0D0p` / `pcmC0D1c` |
| 后摄 | S5K3L8（主线 `s5k2xx`，CCI bus0 addr `0x10`），CSIPHY0/CSID0 4-lane |
| 前摄 | S5K5E8（`s5k5e8.ko`，CCI bus1 addr `0x2d`），CSIPHY1/CSID1 2-lane |
| 蜂窝 | `wwan0` / `wwan1`（MSM8917 主线 modem + ModemManager + `81voltd`），VoLTE 可用 |

## 当前状态

- `baize-hwcheck --markdown`：认证 **Tier 1**（声明 `tier1`，实测 `tier1`）；参考 `docs/RECEIPT.md`。
- 真机已验证：显示、触控、电源键、Wi-Fi、电池、GPU/Turnip、移动数据、通话/VoLTE、短信、
  前后摄像头、电容导航键（菜单/主页/返回上一级）、通话扬声器切换。
- `device.toml` 目前未声明 `[audio]` 段，因此 hwcheck 的 `t2.audio` 为 SKIP；实际
  音频/通话路由已在真机跑通（见 `overlay/usr/bin/baize-call-audio`）。后续如补齐
  `[audio]` 配置即可自动认证 Tier 2/3。

## 目录说明

```
device.toml                 D14 设备画像（所有路径/尺寸均为真机实测）
modules.txt                 相机/网络/电池/触控模块清单
bringup/                    安装到 /etc/init.d/ 的硬件 bring-up 脚本
  battery-bringup            电量计 + 充电器
  touch-bringup              DRM panel + Goodix touch + evdev
  radio-bringup              WCNSS + wcn36xx Wi-Fi
  camera-bringup             i2c-qcom-cci → s5k2xx → s5k5e8 → qcom-camss
  net-bringup                Wi-Fi 连接/ DHCP / 校时（ugglite 版）
  usbserial-bringup          configfs CDC-ACM 串口控制台（COMx）
  modem-daemon               移动数据/VoLTE/ModemManager 看护 + 陈旧 udev 标签清理
  navd-start / navd-watch    电容导航键转发守护启动与拉起守护
cam/
  cam-shot.c                 Tier 3 相机后端（V4L2 media pipeline，前后摄切换）
  s5k5e8.c + Makefile        S5K5E8 前摄 out-of-tree 驱动源码
  README.md                  构建、DTS 节点与加载顺序说明
nav/
  navd.c                     Goodix 三颗电容键 → uinput 手势转发
  README.md                  构建与启动方式
boot/
  assets.md                  内核/固件/DTB 来源与红线说明（不含专有 blobs）
  msm8917-xiaomi-ugglite-camera-front.dts  最终相机 DTB 反编译参考
  msm8917-xiaomi-ugglite-camera-front.dtb  可直接刷入的最终 DTB（参考产物）
overlay/
  usr/bin/baize-call-audio   通话听筒/扬声器 mixer 路由脚本
  usr/bin/mmcli              mmcli 包装：拦截伪 DTMF A/B 切换免提
  etc/udhcpc/wwan.script     wwan0 DHCP 脚本（metric 500，不改 resolv.conf）
  etc/aginx/cellular.toml.example  蜂窝 APN 配置样例
  ui/ugglite-compat-v2.html  注入所有 UI 页的返回手势 + 按钮/状态栏兼容块
  ui/phone-index-ugglite.patch  电话页免提按钮补丁（基于当前 master）
  ui/home-index-ugglite.patch   桌面顶栏间距 + compat 补丁（基于当前 master）
docs/
  FIXES.md                   各硬件/UI 问题的根因、修复、验证记录
  INTEGRATION.md             在上游包上落地本目录的步骤
  RECEIPT.md                 真机 baize-hwcheck 收据
```

## 快速使用

`pack-device.sh` 会自动安装 `device.toml` 和 `bringup/*`：

```sh
./system/scripts/pack-device.sh ugglite \
  --platform system/out/baize-platform-aarch64.tar.gz \
  --cam-bin <构建好的 aginx-cam-shot>
```

其余 `cam/`、`nav/`、`overlay/` 与 `boot/` 需要按 `docs/INTEGRATION.md` 安装/构建。
`cam/cam-shot.c` 已改为包含上游 `jpegenc_tj.h`，可直接配合
`system/scripts/build-cam.sh system/devices/ugglite/cam` 编译。

## 已知限制

- 前摄启动有约 1.5–2 秒黑帧预热，预览约 2.5–3 fps；这是当前 V4L2 软件管线限制。
- `/run/udev/data` 在部分镜像上跨重启保留会导致 `wwan*` 的 `ID_MM_QCOM_SOC=1` 标签
  错配到复用同一 ifindex 的 `wlan0`；`bringup/modem-daemon` 已加入清理逻辑。
- UI 兼容脚本需要同时写入 live `/home/ui/` 与 seed `/usr/share/baize/seed/ui/`；
  热更新/资源更新覆盖 `index.html` 后需重新注入（建议后续由通用壳吸收）。
- 前摄 `s5k5e8.ko` 必须使用与运行内核一致的 clang 版本（真机为 clang-23）编译，
  以保留 BTF/CFI/SCS 元数据。

## 溯源

- 设备：Xiaomi Redmi Note 5A（`ugglite`），真机实测日期 2027-01-02。
- 上游内核：postmarketOS / Nura mainline `7.1.3-msm89x7`。
- 未包含任何原厂专有二进制、工厂镜像或真实设备串号；DTB/DTS 仅包含主线开源设备树
  与为前摄补丁新增的节点。
