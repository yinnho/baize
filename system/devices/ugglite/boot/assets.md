# ugglite boot / 内核 / 固件来源与 DTB 说明

## 平台来源（不随仓库提交任何专有二进制）

| 项目 | 来源 | 说明 |
|---|---|---|
| 内核 / 模块 | Nura (postmarketOS) mainline `7.1.3-msm89x7` | 真机运行 `uname -r = 7.1.3-msm89x7`；模块树来自宿主机 `/lib/modules`，由 `pmos-ride` 的 `/init` bind-mount |
| 引导 | lk2nd（ugglite） | 从 boot 分区引导 mainline 内核；`baize v0.1.12` 经 `pmos-ride` 启动 |
| Wi-Fi / ADSP / modem 固件 | 原 postmarketOS 镜像 `/lib/firmware/postmarketos` | 不在本目录提交；由用户的 pmOS 安装提供 |
| 设备树 | 主线 `msm8917-xiaomi-ugglite.dts` + 本目录前摄节点补丁 | DTS/DTB 均为开源设备树产物，不含串号/校准数据 |
| 前摄驱动 | `cam/s5k5e8.c`（本目录，GPL-2.0） | out-of-tree 编译为 `s5k5e8.ko`，使用运行内核同版本 clang-23（BTF/CFI/SCS） |

## DTB 文件

- `msm8917-xiaomi-ugglite-camera-front.dtb`：真机验证通过的最终 DTB（含后摄 + 前摄节点）。
- `msm8917-xiaomi-ugglite-camera-front.dts`：由上述 DTB 反编译得到的参考文本，方便核对节点和
  phandle；正式合入时请将以下改动落到主线 `msm8917-xiaomi-ugglite.dts` 源文件。

真机 boot 分区（`/dev/mmcblk0p48` → `/dev/loop0p1`）根目录的
`msm8917-xiaomi-ugglite.dtb` 即此文件；原 DTB 已备份在设备
`/root/msm8917-xiaomi-ugglite.dtb.pre-front-20270102`。

## 前摄设备树改动要点

1. **Regulator phandles**
   - `pm8937` / `pm8916` regulators 中给 `l17`、`l22`、`l23` 增加稳定 phandle；
     前摄使用 `avdd-supply` = L22（2.85V）、`dvdd-supply` = L23（1.2V）、
     `dovdd-supply` = L6（1.8V）。
2. **Pinctrl / GPIO**
   - CAMSS 的 `camss-mclk0-default-state`、`camss-mclk1-default-state` 提供 MCLK0/MCLK1
     pinctrl（MCLK1 = GPIO27）。
   - 后摄：`cam-sensor-rear-default-state`（GPIO35/36）+ `cam-standby-hog`。
   - 前摄：`cam-sensor-front-default-state`（GPIO39/40，function=gpio）+
     `cam-front-standby-hog`。
3. **CAMSS**
   - `status = "okay"`，`vdda-supply` 指向 1.8V/1.2V 供电；
   - `ports` 下新增 `port@1`，endpoint：`clock-lanes = <7>`，
     `data-lanes = <0 1>`，`remote-endpoint` 指向前摄 endpoint。
4. **CCI / I2C**
   - `cci@1b0c000` `status = "okay"`；
   - `i2c-bus@0`（`clock-frequency = 0x61a80`）挂 `camera-sensor@10`：
     `compatible = "samsung,s5k3l8"`，`reset-gpios = <&tlmm 36 GPIO_ACTIVE_LOW>`，
     `avdd/dvdd/vio/aux-supply`，`orientation = <1>`，`rotation = <270>`，4-lane endpoint
     连到 CAMSS `port@0`。
   - `i2c-bus@1` 挂 `camera-sensor@2d`：
     `compatible = "samsung,s5k5e8"`，`reg = <0x2d>`，
     `clocks = <&camss_top_ahb>`（24 MHz，`assigned-clock-rates = <24000000>`），
     `pinctrl-0 = <front_default mclk1_default>`，`reset-gpios = <&tlmm 40 GPIO_ACTIVE_LOW>`，
     `orientation = <1>`，`rotation = <270>`；endpoint：`data-lanes = <0 1>`，
     `link-frequencies = /bits/ 64 <418000000>`，连到 CAMSS `port@1`。

## 真机验证过的启动与加载

- boot DTB md5（真机）：`79791b6fcd9981b6748ca06101f39c35`（本目录同名 DTB）。
- 驱动加载：`bringup/camera-bringup` =
  `i2c-qcom-cci` → `s5k2xx` → `s5k5e8` → `qcom-camss`。
- 结果：`i2c 4-002d` 探测成功，前置预览/拍照与后置拍照/切换均正常。
