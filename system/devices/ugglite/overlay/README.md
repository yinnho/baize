# overlay 文件说明

这些文件不会由 `pack-device.sh` 自动安装，需要按 `docs/INTEGRATION.md` 复制到设备。

- `usr/bin/baize-call-audio`：通话听筒/扬声器 `amixer` mixer 路由脚本（`speaker`/`earpiece`）。
- `usr/bin/mmcli`：`mmcli` 包装脚本；拦截电话页发来的 `--send-dtmf=A/B` 伪 DTMF 切免提，
  其余参数透传给 `/usr/bin/mmcli.real`（安装前先把原 `mmcli` 改名为 `mmcli.real`）。
- `etc/udhcpc/wwan.script`：`wwan0` DHCP 脚本，设置 metric 500 默认路由，不改 `resolv.conf`。
- `etc/aginx/cellular.toml.example`：蜂窝 APN 配置样例（真机使用 `ctlte`，按需替换）。
- `ui/ugglite-compat-v2.html`：追加到所有 UI 页面的兼容块——按钮不换行、左缘右滑返回
  （配合 `navd` 右键）、以及桌面顶栏适配的说明。
- `ui/phone-index-ugglite.patch`：对当前 master `seed/ui/apps/phone/index.html` 的补丁，
  新增 `#btnSpeaker` 免提按钮并追加 compat 块。
- `ui/home-index-ugglite.patch`：对当前 master `seed/ui/home/index.html` 的补丁，
  调整 `.topbar` 高度/内边距并追加 compat 块。

注意：系统/资源更新会覆盖 `/home/ui`（live）与 `/usr/share/baize/seed/ui`（seed），
两处都要写入；生效需重开应用或重启 `aginx-term`。
