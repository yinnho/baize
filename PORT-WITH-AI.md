# 用 AI 一步步给旧手机装上白泽 · Port `baize` with an AI Agent

没写过 Linux 驱动、没碰过内核源码，也完全可以把手里的闲置旧安卓手机改造成一台原生运行 **白泽（`baize`）** 的个人 AI 手机。

这份指南把整套移植拆成了 **5 段可直接复制粘贴的提示词**，适用于任何 AI 编程助手（**Claude Code / Codex / Antigravity / Cursor**）。你只需要提供一台手机、一根 USB 数据线和一台电脑。

> 技术参考与完整机型清单见 [**`PORTING.md`**](PORTING.md)。

---

## 准备工作

1. 一台可解锁 Bootloader 的 ARM64 旧手机（优先挑 [`PORTING.md`](PORTING.md#b-nura原-postmarketoscommunity-arm64-智能手机实查清单首选-pmos-ride12-天跑通) 里核心全绿的机型，如一加 6T、一加 6、红米 K20 / 小米 9T、POCO X3 NFC、Pixel 3a / 3a XL、红米 Note 4X 等）。
2. 一根能传数据的 USB 线（不是纯充电线）。
3. 在 GitHub 上把 [`yinnho/baize`](https://github.com/yinnho/baize) 点 **Fork** 并 `git clone` 到本地，在仓库目录里打开你的 AI 编程助手。

---

## 第 1 步：问 AI 我的手机能不能装白泽

把 `<你的手机型号>` 换成你的真机型号（尽量带具体型号码，例如 `OnePlus 6 A6000` 或 `Pixel 3a`），复制下面这段发给 AI：

```text
我想把这台旧手机改装成 baize（白泽）OS：<你的手机型号>。
请帮我按 postmarketOS 主线标准查清楚以下 5 件事，用最通俗的语言回答「推荐 / 可以尝试 / 不建议」及原因：
1. 它的 Bootloader 能否解锁？需要官方申请还是直接 fastboot 解锁？
2. 它是 ARM64 (aarch64) 吗？芯片（SoC）是什么？
3. Nura / postmarketOS Wiki (wiki.nura.eco/wiki/Devices) 是否收录了它？属于 Community 还是 Testing？是否用主线内核（mainline）？
4. 屏幕 (Screen)、触控 (Touch)、Wi-Fi、电池 (Battery)、音频 (Audio)、3D 加速 (GPU) 哪些已经能用？
5. 它在 postmarketOS 里的设备代号是什么？
```

- **推荐**：属于 postmarketOS `Community` 且 Screen + Touch + Wi-Fi + Battery 都正常 → 直接进入第 2 步，**通常 1–2 天跑通**。
- **不建议**：锁 Bootloader 或没有主线内核 → 建议换一台清单里的二手手机，或 [开一个机型申请 Issue](https://github.com/yinnho/baize/issues/new?template=device_request.yml) 看看社区有没有人一起攻。

---

## 第 2 步：备份原厂数据与系统（绝不跳过）

解锁 Bootloader 会清空手机数据。把下面这段发给 AI：

```text
在动任何刷机命令之前：请用小白能看懂的步骤告诉我，如何把我的 <你的手机型号> 做完整备份，并下载好官方救砖包，保证万一想恢复原厂 Android 时随时能刷回去。
```

---

## 第 3 步：解锁 Bootloader 并刷入 postmarketOS（`console` 版）

不需要装图形桌面，只要让手机跑起最轻量的 postmarketOS 控制台版并且电脑能通过 USB SSH 登录即可。把下面这段发给 AI：

```text
我已经备份好了数据。请一步一步教我：
1. 解锁 <你的手机型号> 的 Bootloader；
2. 安装 postmarketOS 的最轻量 `console` 版本（优先用官方预构建镜像 images.postmarketos.org，没有的话再用 pmbootstrap）；
3. 重启后通过 USB 线 `ssh user@172.16.42.1` 登录到手机。

重要规则：
- 任何会向手机写数据的命令（fastboot flash / erase / dd 等），执行前必须先向我解释后果并等我确认；
- 每次只走一步，等我贴回输出结果再走下一步。
```

**完成标志**：电脑终端能成功 `ssh user@172.16.42.1` 进入手机命令行。

---

## 第 4 步：让 AI 带你把白泽装进 `/baize` 并点亮屏幕

连上手机 SSH 后，在 `baize` 仓库根目录把下面这段直接粘贴给 AI：

```text
请先阅读本仓库的 PORTING.md、system/devices/_template/device.toml 和 system/scripts/pack-device.sh。
我的手机是 <你的手机型号>（代号 <codename>，芯片 <SoC>），现在已经刷好 postmarketOS console，可以通过 `ssh user@172.16.42.1` 登录。

请带我按以下步骤完成白泽 Tier 1 上机：
1. 通过 SSH 实测我这台真机的 DRM 分辨率、触控与电源键 evdev 节点、网卡名和电池 sysfs 路径（严禁猜测）；
2. 复制 `system/devices/_template/` 为 `system/devices/<codename>/`，只填入实测真值（先冲 Tier 1，未调通的音频/相机/quirks 段留空），并跑 `system/scripts/check.sh lint` 验证通过；
3. 从 GitHub Releases 下载预编译的 `baize-platform-aarch64.tar.gz`（不要让我从头编译整套 Rust），用 `./system/scripts/pack-device.sh <codename>` 打出该机白泽根包；
4. 把根包传到手机解压到 `/baize`，通过 `/etc/kernel-cmdline.d/99-baize.conf` 写入 `init=/baize/init` 并执行 `postmarketos-mkinitfs`（利用 ride-init 的失败自动回退保护，不破坏原 postmarketOS）；
5. 重启进入白泽后，帮我跑 `/usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown` 出具真机验收收据。

严格遵守以下红线：
- 绝对不要修改 `system/crates/` 里的任何代码；
- 绝对不要把任何原厂固件/专有二进制/我的个人隐私或设备串号提交进 git；
- 任何写分区、改引导或重启命令，执行前先告诉我并等我确认。
```

**完成标志**：手机亮屏进入白泽原生桌面、触控可用、Wi-Fi 联网，并且拿到 `baize-hwcheck --markdown` 的 **Tier 1 PASS** 收据！

> **开机后第 1 件事——接入你自己的大模型（BYOK）**：开源平台包里不含任何私人 API Key。点开白泽桌面上的 **「设置 → 大模型设置」**，一键选择 **DeepSeek / 硅基流动 / 通义千问 / OpenRouter / OpenAI / 本地 Ollama**，粘贴你自己的 API Key，点「测试连接 → 保存并生效」即可立刻和白泽对话（无屏设备直接编辑 `/etc/aginx/env` 写入 `OPENAI_BASE_URL`、`OPENAI_API_KEY`、`OPENAI_MODEL` 后执行 `aginx-svc restart aginx-agent`）。

---

## 第 5 步：提交 PR，以及按需继续升级 Tier 2 / Tier 3

拿到 Tier 1 收据后就可以立刻提 PR 合入主线，让全网同款手机用户直接受益：

```text
请帮我检查 `git status` 和 `git diff`，确认只新增/修改了 `system/devices/<codename>/`、没有任何专有固件或隐私泄露，再跑一遍 `system/scripts/check.sh lint`。
然后按 `.github/PULL_REQUEST_TEMPLATE/device_port.md` 帮我起草一份完整的 PR 描述，附上刚跑出来的 `baize-hwcheck --markdown` 真机收据。
```

如果你想继续挑战更高级功能，可以随时对 AI 说：
- **升级 Tier 2（语音 + GPU 加速）**：`请带我排查这台手机在白泽里的 ALSA 录放音（/dev/snd/pcmC*）与 Mesa Turnip/Freedreno GPU 渲染，把 UCM 初始化脚本放到 bringup/audio-bringup，补齐 [audio] 后重跑 baize-hwcheck。`
- **升级 Tier 3（拍照 / 扫码 + 移动数据）**：`请帮我用 libcamera / v4l2 写一个轻量的 /usr/bin/aginx-cam-shot 拍照脚本放进本机配置，并测试 ModemManager 蜂窝数据，重跑 baize-hwcheck。`
