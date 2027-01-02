# cam — 相机后端与 S5K5E8 驱动

## 文件

- `cam-shot.c`：白泽 Tier 3 相机后端，V4L2 media pipeline 采集 + 软件 debayer /
  AE / WB / 降噪 + JPEG 预览/拍照。兼容 `aginx-cam-shot` CLI 契约，支持 `--front`
  在前摄（`s5k5e8` / `msm_csiphy1` / `msm_csid1`）与后摄（`s5k3l8` / `msm_csiphy0` /
  `msm_csid0`）间切换，两个链路互斥。
- `s5k5e8.c` + `Makefile`：S5K5E8 前摄 out-of-tree V4L2 sensor 驱动（主线 7.1.3）。
- `../boot/msm8917-xiaomi-ugglite-camera-front.dtb`：已应用前摄节点的 boot DTB。

## 构建 cam-shot

仓库 `system/scripts/build-cam.sh` 会用 zig 把 `cam-shot.c` 与上游 `jpegenc_tj.c`
静态链接成 `out/cam/aginx-cam-shot`：

```sh
./scripts/build-cam.sh devices/ugglite/cam
```

（真机原二进制也是在 `rootfs/src` 的 `jpegenc.h` 下编译；此处改成包含上游
`jpegenc_tj.h`，接口 `jpeg_encode_rgb24()` 相同。）

## 构建 s5k5e8.ko

真机内核 `7.1.3-msm89x7` 开启 BTF/CFI/SCS，必须用同版本 clang-23：

```sh
make -C /path/to/linux-7.1.3 M=$PWD/devices/ugglite/cam \
  LLVM=-23 LOCALVERSION= modules
```

安装到 `/lib/modules/7.1.3-msm89x7/kernel/drivers/media/i2c/s5k5e8.ko`。
`bringup/camera-bringup` 的加载顺序：
`i2c-qcom-cci` → `s5k2xx` → `s5k5e8` → `qcom-camss`。

## 前摄硬件 / DTS 要点

- 传感器：Samsung S5K5E8，CCI bus1，i2c 地址 `0x2d`（设备节点 `4-002d`）。
- MCLK1 = GPIO27（CAMSS `camss-mclk1-default-state`，`clock-frequency` 24MHz）。
- RESET1 = GPIO40（低有效，`reset-gpios = <&tlmm 40 GPIO_ACTIVE_LOW>`）；
  STANDBY1 = GPIO39，`cam-sensor-front-default-state` 将 GPIO39/40 配为 GPIO，
  DTS 中带 `cam-front-standby-hog` 节点。
- 供电：PM8937 L22 = 2.85V（avdd）、L23 = 1.2V（dvdd）、L6 = 1.8V（dovdd/L6）。
- CSI：CSIPHY1 / CSID1 2-lane，`data-lanes = <0 1>`，link frequency 418 MHz；
  `camss` `port@1` endpoint 连到前摄 endpoint。
- 数据格式：S5K5E8 2×2 Bayer binning → 1296×972 预览；拍照 1080×1440。

## 已知限制

- 前摄启动约 1.5–2 秒预热黑帧；预览约 2.5–3 fps（软件管线）。
- `--test-pattern 2` 下后摄原始电平偏低（mean≈8）是硬件/驱动正常现象，不是相机故障。
