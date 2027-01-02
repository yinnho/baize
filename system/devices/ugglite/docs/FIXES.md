# ugglite 适配问题根因、修复与真机验证

## 1. ModemManager 把 `wlan0` 当移动数据口，4G 连接失败

**现象**：ModemManager 显示 LTE 已注册、`packet service state: attached`，但
`mmcli -m 0 --simple-connect=apn=ctlte,ip-type=ipv4` 立即失败，bearer 报错：
`Unsupported QMI kernel driver for 'net/wlan0': wcn36xx`。

**根因**：`/run/udev/data` 在该镜像上会跨重启保留，而 `ifindex` 重启后会重新分配。
旧 `wwan*` 的 `ID_MM_QCOM_SOC=1` 标签留在 `n5` 等文件上，重启后 `wlan0` 复用了同一
ifindex，ModemManager 把 `wlan0`（wcn36xx）误识别为 `qcom-soc` 数据口。

**修复**：`bringup/modem-daemon` 的 `write_udev_tags()` 先扫描 `/run/udev/data/n*`：
带 `ID_MM_QCOM_SOC=1` 但当前 ifindex 不属于 `wwan*` 的陈旧文件直接删除，再写入当前
`wwan0..3` 与 `wwan0at0/1` 标签；同时用 `wwan.script` 为 `wwan0` 配置 metric 500 默认路由。

**验证**：重启后日志出现 `purged stale udev tags: /run/udev/data/n4 (owner=wlan0)`；
随后 modem `connected`，`wwan0` 获得 `10.131.66.198/30`，默认路由 `metric 500`，
`ping -I wwan0 223.5.5.5` 3/3 成功 0% 丢包；`81voltd` 启动。

## 2. 三颗电容导航键与“返回上一级”

**现象**：Goodix 触摸屏把三颗电容键上报为 `KEY_LEFTMETA`(125) / `KEY_F1`(59) /
`KEY_F2`(60)，白泽原壳未映射；返回键无法返回上一级。

**修复**：
- `nav/navd.c` 创建 uinput 虚拟触摸设备 `/dev/input/navtouch`，原样转发真实触摸事件；
  三颗键分别合成：左键点胶囊菜单 `(587,52)`、中键点胶囊关闭 `(665,52)`、
  右键从左边缘 `(2,640)` 向右滑动。
- `overlay/ui/ugglite-compat-v2.html` 追加到所有 UI 页面：监听左缘右滑，优先点击页面
  可见的返回/关闭按钮，否则调用 `baize.close()` / `history.back()`。
- `device.toml` 将 `[input.term].touch_device` 指向 `/dev/input/navtouch`。

**验证**：设置 → Wi-Fi 详情页按返回回到设置主页；设置主页按返回回到白泽桌面。

## 3. 前置 S5K5E8 无法调用（点前置只把后摄翻转）

**根因**：主线内核无 S5K5E8 驱动/设备树节点，原 `aginx-cam-shot` 只有后摄链路。

**修复**：
- `cam/s5k5e8.c`：out-of-tree 前摄驱动；i2c `4-002d`（CCI bus1），MCLK1=GPIO27，
  RESET1=GPIO40（低有效），STANDBY1=GPIO39（拉高退出 standby）；供电 PM8937
  L22=2.85V、L23=1.2V、L6=1.8V；CSIPHY1/CSID1 2-lane，`data-lanes=<0 1>`，link 418MHz。
- `boot/` DTS/DTB：新增前摄 regulator phandles、pinctrl、GPIO hog、`camss port@1`
  endpoint 与 CCI bus1 sensor 节点（详见 `boot/assets.md`）。
- `bringup/camera-bringup` 顺序：`i2c-qcom-cci s5k2xx s5k5e8 qcom-camss`。
- `cam/cam-shot.c`：新增 `--front` 选择 `s5k5e8`/`msm_csiphy1`/`msm_csid1`（后摄保持
  `s5k3l8`/`msm_csiphy0`/`msm_csid0`），修复自动曝光/白平衡/降噪/预览节流；前摄 2×2
  Bayer binning 到 1296×972，拍照 1080×1440。

**验证**：前摄测试彩条正常；自动曝光预览可见房间画面；前/后摄切换与拍照落盘正常，
后摄像素质量同步改善。限制：前摄启动约 1.5–2 秒预热黑帧，预览约 2.5–3 fps。

## 4. 通话无法切换扬声器

**修复**：
- `overlay/ui/phone-index-ugglite.patch`：电话页新增 `#btnSpeaker`（仅通话中且非振铃
  显示），点击调用 `window.baize.phoneDtmf(call_id, "A"/"B")`。
- `overlay/usr/bin/mmcli` 包装脚本：拦截 `--send-dtmf=A` → `baize-call-audio speaker`，
  `B` → `earpiece`，其余参数透传 `/usr/bin/mmcli.real`。
- `overlay/usr/bin/baize-call-audio`：通过 `amixer -c 0 cset` 切换 `HPHL`、`EAR_S`、
  `RDAC2 MUX`、`RX1 MIX1 INP1`、`Speaker Switch` 等 mixer 路由。

**验证**：通话中点击免提，mixer 切换到扬声器链路；再次点击恢复听筒链路。

## 5. UI 兼容（按钮换行 / 桌面状态栏过低 / 更新后丢失）

**修复**：`overlay/ui/ugglite-compat-v2.html` 给按钮类元素加 `white-space: nowrap`，
缓解 720×1280 小屏按钮换行；桌面 `.topbar` 高度 `104px → 78px`、padding
`36px → 6px`，缩短状态栏与屏幕顶部距离（见 `home-index-ugglite.patch`）。

**注意**：v0.1.12 的系统/资源更新会覆盖 `/home/ui/apps/*/index.html` 与
`/usr/share/baize/seed/ui`。当前方案同时写 live 与 seed；更新后需重新注入（建议后续
把返回手势和基础兼容并入通用壳/更新流程）。
