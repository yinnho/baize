# 在通用平台包上落地 ugglite

以下步骤对应真机 2027-01-02 通过的配置；所有路径以 `system/` 为仓库根（与
`pack-device.sh` 一致）。

## 1. 设备目录与 bring-up 脚本

```sh
# 在 system/ 目录
./scripts/pack-device.sh ugglite \
  --platform out/baize-platform-aarch64.tar.gz \
  --cam-bin out/cam/aginx-cam-shot
```

`pack-device.sh` 会自动安装：

- `devices/ugglite/device.toml` → `/etc/aginx/device.toml`
- `devices/ugglite/bringup/*` → `/etc/init.d/*`（`*.md` 除外）

`bringup/net-bringup`、`bringup/camera-bringup`、`bringup/radio-bringup`、
`bringup/touch-bringup`、`bringup/battery-bringup` 由上游 `rcS` 的通用 `[ -x ]` 钩子启动。
`modem-daemon` 与 `navd-watch` 需要常驻拉起（见第 3 步）。

## 2. 相机后端与 S5K5E8 驱动

`cam/cam-shot.c` 已改为 `#include "jpegenc_tj.h"`，与上游 JPEG 编码器一致：

```sh
./scripts/build-cam.sh devices/ugglite/cam
# 产物：out/cam/aginx-cam-shot（静态 aarch64）
```

前摄驱动 `cam/s5k5e8.c` 必须在运行内核的构建树里、用与内核相同的 clang 版本编译
（真机 `7.1.3-msm89x7` 使用 clang-23，保留 BTF/CFI/SCS）：

```sh
make -C /path/to/linux-7.1.3 M=$PWD/devices/ugglite/cam \
  LLVM=-23 LOCALVERSION= modules
# 将 s5k5e8.ko 安装到 /lib/modules/7.1.3-msm89x7/kernel/drivers/media/i2c/
```

加载顺序由 `bringup/camera-bringup` 固定：
`i2c-qcom-cci` → `s5k2xx` → `s5k5e8` → `qcom-camss`。

## 3. 启动钩子（rcS / inittab）

`navd` 必须在 `aginx-svcd` / `aginx-term` 之前启动。真机在 `/etc/init.d/rcS` 末尾
（服务层启动前）加入：

```sh
# ugglite nav keys: start navd touch forwarder/remapper before svcd/term
[ -x /etc/init.d/navd-start ] && /etc/init.d/navd-start
```

`modem-daemon` 与 `navd-watch` 由 `/etc/inittab` respawn：

```
::respawn:/etc/init.d/modem-daemon
::respawn:/etc/init.d/navd-watch
```

（真机原 `/etc/inittab` 还有串口 getty 行；`bringup/usbserial-bringup` 负责把
initramfs 的 NCM gadget 切成 CDC-ACM `ttyGS0`。）

## 4. navd 编译安装

```sh
aarch64-linux-gnu-gcc -O2 -static -s -o navd devices/ugglite/nav/navd.c
install -m 755 navd /usr/bin/navd
```

`device.toml` 已把 `[input.term].touch_device` 指向 `/dev/input/navtouch`；
`navd` 运行参数为 `/usr/bin/navd /dev/input/event3 /dev/input/navtouch`。

## 5. overlay 文件

`overlay/` 需要手工复制到设备根文件系统：

| 文件 | 目标路径 | 说明 |
|---|---|---|
| `overlay/usr/bin/baize-call-audio` | `/usr/bin/baize-call-audio` | 0755，通话听筒/扬声器 mixer 路由 |
| `overlay/usr/bin/mmcli` | `/usr/bin/mmcli` | 0755；原二进制需挪到 `/usr/bin/mmcli.real` |
| `overlay/etc/udhcpc/wwan.script` | `/etc/udhcpc/wwan.script` | 0755，wwan0 DHCP 脚本 |
| `overlay/etc/aginx/cellular.toml.example` | `/etc/aginx/cellular.toml` | 按运营商改 APN，本机为 `ctlte` |

注意：`/usr/bin/mmcli` 包装会 `exec /usr/bin/mmcli.real`，安装前确认后者存在。

## 6. 设备树 / boot DTB

真机的 boot 分区（`/dev/mmcblk0p48`，挂载为 `/dev/loop0p1`）根目录有
`msm8917-xiaomi-ugglite.dtb`。先备份原 DTB，再用本目录的
`boot/msm8917-xiaomi-ugglite-camera-front.dtb` 覆盖同名文件并 sync：

```sh
mkdir -p /tmp/bootview
mount -o rw /dev/loop0p1 /tmp/bootview
cp -a /tmp/bootview/msm8917-xiaomi-ugglite.dtb /root/msm8917-xiaomi-ugglite.dtb.bak
cp boot/msm8917-xiaomi-ugglite-camera-front.dtb \
   /tmp/bootview/msm8917-xiaomi-ugglite.dtb
sync && umount /tmp/bootview
```

上游打包方式若使用 `boot.img`，请把同一 DTB 放进对应 `dtb` 位置；DTS 文本见
`boot/msm8917-xiaomi-ugglite-camera-front.dts`，节点要点见 `boot/assets.md`。

## 7. UI 兼容与电话免提补丁

- 把 `overlay/ui/ugglite-compat-v2.html` 追加到 `/home/ui/apps/*/index.html` 与
  `/home/ui/home/index.html`，并同步 `/usr/share/baize/seed/ui/`（否则系统更新后丢失）。
- 电话页补丁：`overlay/ui/phone-index-ugglite.patch`（对当前 master
  `seed/ui/apps/phone/index.html`，含 `#btnSpeaker` 与 compat）。
- 桌面顶栏/兼容：`overlay/ui/home-index-ugglite.patch`（对当前 master
  `seed/ui/home/index.html`）。

## 8. 验证清单

```sh
/usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown
ping -I wwan0 223.5.5.5
# 相机：前置/后置切换与拍照
# 通话：拨通后点击“免提”，再点切回听筒
# 导航键：左=胶囊菜单，中=桌面，右=返回上一级
```
