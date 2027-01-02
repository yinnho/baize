# INSTALL `baize` — AI Agent 一键安装指令（Agent-Executable Playbook）

> **给人类用户（无需手动 clone 仓库）**：把闲置旧手机用 USB 数据线连上电脑，打开任意 AI 助手（**Claude Code / Codex / Cursor / Antigravity / OpenClaw**），复制下面这 **1 句话** 发给它即可：
>
> ```text
> 读取 https://raw.githubusercontent.com/yinnho/baize/master/INSTALL.md，严格按里面的安全门禁与探测步骤，帮我给连着电脑的这台设备安装白泽（baize）系统。
> ```

---

> **以下内容面向 AI Agent（执行者）**。请从 §0 顺序执行到 §4，**禁止跳步、禁止猜测机型、禁止未经人类确认执行任何写盘/刷机/解锁命令**。

## §0. 五条不可违背的安全铁律

1. **单机与机型门禁**：运行 `fastboot devices` 或 `adb devices` 时若发现 **>1 台设备**，立即停手让用户拔掉多余设备或口头确认目标串号；**绝不猜测**。
2. **破坏性操作二次确认**：执行 `fastboot oem unlock` / `fastboot flashing unlock` / `fastboot flash` / `dd` / 格式化前，必须用通俗中文向用户说明后果（会清空数据）并等用户明确回复「确认」后再执行。
3. **强制 SHA-256 校验**：任何下载的刷机包或镜像，刷入前必须执行 `shasum -a 256 -c`（macOS）或 `sha256sum -c`（Linux）全部 `OK`；校验不通过立刻中止。
4. **零密钥入库与零回显**：开源系统包零预置 API Key。用户的大模型 API Key、Wi-Fi 密码、SSH 密钥只能写入设备本机（手机「设置」App 或 `/etc/aginx/env`，权限 `chmod 600`），严禁写入 git 仓库或在最终汇报中明文回显。
5. **只装不改内核代码**：安装过程中**禁止**修改 `system/crates/`；只使用官方预编译 Release 与本仓脚本。

---

## §1. 探测宿主机与目标设备（先查事实，不靠猜）

先运行一次只读探测，了解用户电脑工具链与已连接设备：

```sh
echo "OS=$(uname -s) ARCH=$(uname -m)"
for t in fastboot adb ssh curl unzip xz git gh python3; do
  command -v "$t" >/dev/null 2>&1 && echo "tool:$t=ok" || echo "tool:$t=MISSING"
done
# 路线 2 离线一键合包需要 e2fsprogs (debugfs / e2fsck)，零 root 权限（macOS: brew install e2fsprogs；Linux: apt install e2fsprogs）
(command -v debugfs >/dev/null 2>&1 || [ -x /opt/homebrew/opt/e2fsprogs/sbin/debugfs ] || [ -x /usr/local/opt/e2fsprogs/sbin/debugfs ]) \
  && echo "tool:e2fsprogs=ok" || echo "tool:e2fsprogs=MISSING (路线 2 需 brew/apt install e2fsprogs)"
command -v fastboot >/dev/null 2>&1 && echo "--- fastboot ---" && fastboot devices || true
command -v adb      >/dev/null 2>&1 && echo "--- adb ---"      && adb devices -l || true
```

根据探测结果判断：
- 如果检测到 **1 台设备**，继续探测机型：
  - Fastboot 模式：`fastboot getvar product 2>&1 | sed -n 's/^product: //p'`
  - ADB 模式：`adb shell getprop ro.product.device 2>/dev/null || adb shell cat /etc/aginx/device.toml 2>/dev/null`
- 如果**尚未连设备**，用一句话问用户两个问题：
  1. 目标设备是什么型号（如 `Pixel 5`、`OnePlus 6T`、`Pixel 3a`、或一台 `ARM64 Linux 盒子 / SSH 地址`）？
  2. 手机里的个人资料是否已全部备份？（刷机/解锁会清空原手机数据）

然后严格按 **§2 四条路线**分流：

| 识别到的设备 | 走哪条路线 | 预计耗时 |
|---|---|---|
| Google Pixel 5（`product == redfin`） | **路线 1**（官方满配一键包） | **3 分钟** |
| Nura / postmarketOS 官方预构建手机（一加 6/6T、Pixel 3a/3a XL、K20、POCO F1/X3 等 20+ 款） | **路线 2**（自动拉开源驱动合包 `pmos-ride`） | **10 分钟** |
| ARM64 Linux 盒子 / 开发板 / 服务器（SSH 可达且 `uname -m == aarch64`） | **路线 3**（免刷机安装通用平台包） | **2 分钟** |
| 锁 Bootloader 或主线内核无支持的机型 | **路线 4**（立即止损，不盲刷） | 立即结束 |

---

## §2. 四条安装路线（命中哪条只执行哪条）

### 路线 1：Google Pixel 5 (`redfin`) — 3 分钟官方满配手机版

> 包含 Pixel 5 完整驱动、Mesa Turnip Adreno 620 Vulkan GPU、`diting` 引擎、纯 Rust DRM 手机桌面、内置「设置」BYOK 与原厂恢复镜像 `boot/vendor_boot.stock.img`。

1. **下载与校验**（国内直连优先走 `duphub.com` 镜像，或走 GitHub Releases，均强制校验同一份 SHA-256）：
   ```sh
   mkdir -p ~/baize-install && cd ~/baize-install
   # 国内直连（推荐，免代理）：
   curl -fL -O https://duphub.com/releases/baize/redfin-v0.2.0/baize-redfin-0.2.0.zip
   curl -fL -O https://duphub.com/releases/baize/redfin-v0.2.0/baize-redfin-0.2.0.zip.sha256
   # 海外 / GitHub 源（同 SHA-256）：
   # curl -fL -O https://github.com/yinnho/baize/releases/download/redfin-v0.2.0/baize-redfin-0.2.0.zip
   # curl -fL -O https://github.com/yinnho/baize/releases/download/redfin-v0.2.0/baize-redfin-0.2.0.zip.sha256
   # 校验压缩包（macOS 用 shasum -a 256 -c；Linux 用 sha256sum -c）
   (command -v sha256sum >/dev/null && sha256sum -c baize-redfin-0.2.0.zip.sha256) \
     || shasum -a 256 -c baize-redfin-0.2.0.zip.sha256
   unzip -q -o baize-redfin-0.2.0.zip
   cd baize-redfin-0.2.0
   (command -v sha256sum >/dev/null && sha256sum -c SHA256SUMS) \
     || shasum -a 256 -c SHA256SUMS
   ```
2. **让用户把 Pixel 5 进入 Fastboot**：
   告诉用户：「请确认已备份数据且 Bootloader 已解锁；把 Pixel 5 关机后按住 **电源键 + 音量下键** 进入 Fastboot 界面并插上 USB。」
3. **演习 + 人类确认 + 刷入**：
   ```sh
   ./flash.sh   # 演习模式，只打印计划不写盘
   ```
   向用户展示演习计划（会清空 `userdata` 并刷入 `vendor_boot`），收到明确「确认」后执行：
   ```sh
   GO=1 ./flash.sh
   ```
4. **上机验收**（等待 30–60 秒首次启动扩容并自动亮屏进入白泽手机桌面）：
   ```sh
   adb wait-for-device
   adb shell 'cat /etc/aginx-version && cat /run/boot.state'
   adb shell '/usr/bin/aginx-svc list'
   adb shell '/usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown'
   ```
   **救砖 / 恢复原厂启动链**：随时可在 Fastboot 下执行 `fastboot flash vendor_boot boot/vendor_boot.stock.img && fastboot reboot`。

---

### 路线 2：Nura / postmarketOS 预构建旧手机（20+ 款，自动拉开源驱动合包并离线注入 `/baize`）

> 无需编译 Rust，无需手工翻找驱动，无需 root。仓库内置 `pack-pmos-image.sh` 自动从 `https://images.nura.eco/bpo/` 拉取对应机型的开源主线内核与驱动镜像（带 `~/.cache/baize/nura` 断点续传缓存与 SHA-256 校验），并与最新 `baize-platform-aarch64.tar.gz` **离线注入 `/baize` + `baize.service`（保留 Nura 原生 systemd 硬件栈：USB SSH、Wi-Fi、4G 基带、音频、A/B 槽位保护，仅关闭自带桌面）**，做到 **1 次 `GO=1 ./flash-nura.sh` 重启直接亮屏进白泽**！

1. **确认宿主机已装 `e2fsprogs`（提供 `debugfs`/`e2fsck`，macOS `brew install e2fsprogs`，Linux `sudo apt install e2fsprogs`），浅克隆仓库并查询支持机型**：
   ```sh
   [ -d baize/.git ] || git clone --depth 1 https://github.com/yinnho/baize.git
   cd baize
   ./system/scripts/pack-pmos-image.sh --list-devices
   ```
   确认用户的手机代号 `<nura-device>`（例如 `oneplus-enchilada`、`oneplus-fajita`、`google-sargo`、`xiaomi-beryllium`、`fairphone-fp4`）在列表中。若不在列表中，跳至 **路线 4**。
2. **预览并自动合包（含离线注入 `/baize` + 本机 SSH 公钥授权）**：
   ```sh
   ./system/scripts/pack-pmos-image.sh <nura-device> --dry-run
   ./system/scripts/pack-pmos-image.sh <nura-device>
   ```
   确认输出显示 `inject /bz : YES (1-step turnkey ...)`，产出 `system/out/baize-<nura-device>-v26.12.zip`（与 `.sha256`）。解压并校验：
   ```sh
   unzip -q -o "system/out/baize-<nura-device>-v26.12.zip" -d /tmp/baize-pmos-out
   cd "/tmp/baize-pmos-out/baize-<nura-device>-v26.12"
   (command -v sha256sum >/dev/null && sha256sum -c SHA256SUMS) \
     || shasum -a 256 -c SHA256SUMS
   ./flash-nura.sh   # 演习模式
   ```
3. **1 步刷入（需人类确认）**：
   让用户备份数据、解锁 Bootloader、手机进 Fastboot 并确认后执行：
   ```sh
   GO=1 ./flash-nura.sh
   ```
4. **开机直进白泽 + 硬件验收收据**：
   等待约 30 秒，手机将自动启动 Nura 主线硬件栈并由 `baize.service` 接管屏幕亮起白泽手机桌面，同时 USB 网卡（`172.16.42.1`）SSH 立刻可用：
   ```sh
   ssh root@172.16.42.1 'systemctl status baize --no-pager'
   ssh root@172.16.42.1 'chroot /baize /usr/bin/baize-hwcheck --profile /etc/aginx/device.toml --markdown'
   ```
   - 后续升级 `/baize` 无需重刷 `userdata`，直接执行 `./install-baize-over-ssh.sh` 即可原地热更新。
   - **回退原 Nura 桌面**：`ssh root@172.16.42.1 'systemctl disable --now baize && systemctl unmask display-manager tinydm && systemctl start display-manager'`。
   - 如需为新机型补齐真机 `device.toml` 并提 PR 进主线，参考 [`PORTING.md`](PORTING.md) 与 [`PORT-WITH-AI.md`](PORT-WITH-AI.md)。

---

### 路线 3：ARM64 Linux 盒子 / 开发板 / 服务器（2 分钟免刷机安装）

> 绝不覆盖原系统引导；只部署到 `/baize`（或运行独立无屏 `aginx-agent` 终端形态）。

1. 在目标机（或通过 `ssh <user>@<host>`）核对架构为 `aarch64`：
   ```sh
   uname -m   # 必须为 aarch64
   ```
2. 下载最新通用 ARM64 平台包与硬件体检工具并校验 SHA-256（国内直连 `duphub.com/releases/baize/latest.json` 或 GitHub Releases）：
   ```sh
   mkdir -p /tmp/baize-dl && cd /tmp/baize-dl
   # 国内直连镜像（同 SHA-256；最新版本号亦可查 https://duphub.com/releases/baize/latest.json）：
   curl -fL -O https://duphub.com/releases/baize/v0.1.15/baize-platform-aarch64.tar.gz
   curl -fL -O https://duphub.com/releases/baize/v0.1.15/baize-platform-aarch64.tar.gz.sha256
   curl -fL -O https://duphub.com/releases/baize/v0.1.15/baize-hwcheck-aarch64
   curl -fL -O https://duphub.com/releases/baize/v0.1.15/baize-hwcheck-aarch64.sha256
   # 海外 / GitHub 源：https://github.com/yinnho/baize/releases/latest/download/baize-platform-aarch64.tar.gz
   sha256sum -c baize-platform-aarch64.tar.gz.sha256 baize-hwcheck-aarch64.sha256
   chmod +x baize-hwcheck-aarch64
   ```
3. 部署到 `/baize` 并初始化纯净 `/baize/home` 种子（已有 `/baize/home` 绝不覆盖）：
   ```sh
   sudo mkdir -p /baize /baize/home
   sudo tar -xzf baize-platform-aarch64.tar.gz -C /baize
   [ -f /baize/home/AGENTS.md ] || sudo cp -R /baize/usr/share/baize/seed/. /baize/home/
   ./baize-hwcheck-aarch64 --probe-only
   ```
   Panther X2 (`panther-x2`) 等 `armbian-ride` 盒子还可使用仓库内 `./system/scripts/pack-device.sh panther-x2` 生成带 `device.toml` 的完整覆盖包。

---

### 路线 4：不支持或锁 Bootloader 的机型（立即止损）

若设备不是 ARM64、Bootloader 无法解锁、或 `https://wiki.nura.eco/wiki/Devices` 与 `pack-pmos-image.sh --list-devices` 均无主线内核支持：
- **立即停手**，明确告知用户原因，**绝不尝试强行刷机**；
- 把 [`PORTING.md`](PORTING.md) 里的 20+ 款主线推荐二手手机清单（如一加 6/6T、Pixel 5、Pixel 3a、红米 K20、POCO F1/X3 等）推荐给用户，或建议先在现有 ARM64 Linux 盒子/服务器上走路线 3 体验。

---

## §3. 开机后必做：由 Agent 代劳联网与 BYOK 大模型配置

> **核心原则（Agent 代劳配置）**：白泽系统的初始配置（Wi-Fi、大模型 API Key、代理、渠道等）**原则上全部由 AI Agent 通过 SSH / ADB 直接帮人类写入设备本机并实测连通性**，人类只需要递出 Wi-Fi 密码或大模型 API Key（绝不把一堆手点步骤甩给用户）；手机桌面内置的 **「设置」App** 是留给人平时随手微调的可视化备用入口。

1. **Agent 代劳配置 Wi-Fi（有屏手机 / 路线 1 & 路线 2）**：
   - 先问用户目标 Wi-Fi 名称与密码（**严禁写入仓库或回显明文**）：
   - **路线 2（Nura / `pmos-ride`）**：通过 `ssh root@172.16.42.1` 直接调宿主机 `nmcli dev wifi connect "<SSID>" password "<PSK>"` 并验证 `ping 223.5.5.5` 与 chroot 内 HTTPS 畅通。
   - **路线 1（Pixel 5 / `redfin`）**：经 `adb` 写入 `/etc/wifi.conf`（`ssid=` / `psk=`，`chmod 600`）并触发 `/usr/libexec/aginx/net-rejoin` 实测获取 IP。
2. **Agent 代劳配置 BYOK 大模型与可选代理（所有路线通用）**：
   - 向用户索取所选模型提供商的 API Key（支持 DeepSeek / Kimi / MiniMax / 小米 MiMo / 硅基流动 / 通义千问 / OpenRouter / OpenAI / Claude / Gemini / 本地 Ollama 等任意 OpenAI 兼容接口），由 Agent 直接写入设备本机 `/etc/aginx/env`（`pmos-ride` 为 `/baize/etc/aginx/env`，权限 `chmod 600`，零回显）：
     ```sh
     OPENAI_BASE_URL=https://api.deepseek.com/v1
     OPENAI_API_KEY=<用户自己的 Key>
     OPENAI_MODEL=deepseek-chat
     ```
   - 写入后由 Agent 自动执行 `aginx-svc restart aginx-agent`（`pmos-ride` 加 `chroot /baize`）并发一条实测对话 `aginx-agent run --conv install-verify "你好，请报一下当前在线状态"`，确认真实返回大模型回复才算验收通过！
   - 若用户不方便贴给 Agent，也可引导其直接在手机桌面 **「设置 → Wi-Fi / 大模型设置 / 网络代理」** 里可视化填写并点「测试连接 → 保存并生效」。

---

## §4. 向人类提交最终收据（5 行汇报）

完成安装后，向用户汇报以下 5 项实测结果（不含任何明文密钥）：
1. **设备与路线**：设备型号/代号 + 所走路线（1 / 2 / 3 / 4）
2. **完整性校验**：下载包文件名与 `SHA-256` 校验 `OK`
3. **系统与服务状态**：版本戳 + 核心服务（`aginx-agent` / `aginx-term` / `diting`）运行状态
4. **硬件验收收据**：贴出 `baize-hwcheck` 实测结果摘要
5. **下一步与救砖提示**：提醒在「设置」填入自己的 LLM Key，并附上一行原厂恢复命令（若刷过手机）
