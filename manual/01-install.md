# 安装正典 — 白泽机器从零到活（agent 手册 · v2）

> 读者 = **agent**。人只出现在三处：递机器、确认写盘与递秘密、收 5 行收据汇报。
> **完整可机读安装状态机真源已统一至仓根 [`INSTALL.md`](../INSTALL.md)**（标准 Skill 见 [`skills/install-baize/SKILL.md`](../skills/install-baize/SKILL.md)）。
> 执行前请先通读 [`INSTALL.md`](../INSTALL.md) 全文；本页补充主人侧铁律、旧机换壳保记忆流程与已知设备雷区。

---

## 0. 一句话极简入口

把闲置旧手机插上电脑，给任意 AI Agent（Claude Code / Codex / Cursor / Antigravity / OpenClaw）发这一句即可自动识别设备并分流安装：

```text
读取 https://raw.githubusercontent.com/yinnho/baize/master/INSTALL.md，严格按里面的安全门禁与探测步骤，帮我给连着电脑的这台设备安装白泽（baize）系统。
```

## 1. 当前官方 Release 与 4 条路线速查

| 路线 | 适用设备 | 官方产物 / 脚本 | 耗时 |
|---|---|---|---|
| **路线 1** | Google Pixel 5 (`redfin`) | Release `redfin-v0.2.0` (`baize-redfin-0.2.0.zip`，含驱动 + Turnip GPU + `diting` + 原厂恢复包) | 3 分钟 |
| **路线 2** | Nura/pmOS 官方预构建 20+ 款主流旧手机 | `./system/scripts/pack-pmos-image.sh <nura-device>`（自动拉开源主线驱动 + 最新平台包合包） | 10 分钟 |
| **路线 3** | ARM64 Linux 盒子 / 开发板 / 服务器 | Release `Latest` (`v0.1.12`：`baize-platform-aarch64.tar.gz` + `baize-hwcheck-aarch64`) | 2 分钟 |
| **路线 4** | 锁 Bootloader 或主线无支持机型 | 立即止损、绝不盲刷，引导查阅 [`PORTING.md`](../PORTING.md) | 即刻结束 |

## 2. 安全门（多机环境铁律）

- **破坏性操作前必核串号**：`fastboot devices` / `adb devices` 出现 >1 台设备时立即停手问主人，**绝不猜**。
- **刷 `userdata` / 解锁 Bootloader = 毁数据**：必须由主人明确确认已备份后才许执行。
- **SHA-256 钉内容**：所有下载包与镜像必须 `shasum -a 256 -c` / `sha256sum -c` 全 `OK` 才允许刷入或解包。
- **秘密永不入库、永不回显**：大模型 API Key（BYOK）、Wi-Fi 密码、SSH 密钥只落设备本机（手机内置「设置」App 或 `chmod 600` `/etc/aginx/env`）。

## 3. 出生礼与「旧身体换壳保记忆」

- **新机出生礼**：仅在 `/home` 尚无人格树（无 `/home/AGENTS.md`）时播入开源 `seed/`；**已有记忆的机器永不重置**（一台设备一只白泽，各长各的记忆）。
- **日常升版 ≠ 重装**：已服役设备日常升版走机上 `aginx-update apply <签名 manifest>`（A/B 对槽写入，`/home` 原位不动），**禁止**把 `flash.sh` 当升级。
- **同机重刷 / 旧身体换壳保记忆**：
  1. 刷机前在旧机在线时，整树导出 `/home`（人格、`knowledge/`、文档与研究目录）到宿主机安全位置（秘密不随备份外流）；
  2. 按 [`INSTALL.md`](../INSTALL.md) 完成新系统刷入、联网与 BYOK 配置；
  3. 用 `baize adopt <导出的knowledge目录>` 做一次性血缘归一化导入（过三关验收；未通过条目落 rejects 报告，不静默丢弃）；
  4. 验收：名册既有出厂底模，也有认祖归宗的旧正典。

## 4. 已知设备雷区（实机踩过才记入）

- **Pixel 5 (`redfin`) 改 root 密码**：务必用 `busybox chpasswd -c sha512`（裸 `chpasswd` 走 DES 会 8 字符截断）；或优先写 `/root/.ssh/authorized_keys`。
- **Pixel 5 重启**：优先使用机上 `/usr/bin/aginx-reboot reboot`，避免裸 `adb reboot` 偶发挂死。
- **Pixel 5 恢复原厂启动链**：Fastboot 下执行 `fastboot flash vendor_boot boot/vendor_boot.stock.img && fastboot reboot`。
- **多地点 Wi-Fi**：凭据只写设备本机 `/etc/wifi.conf`（`chmod 600`），不抄入宿主机仓库。

## 5. 收尾汇报（验收 = 核事实）

安装完成后向主人提交 5 行实测收据：设备型号与所走路线、`SHA-256` 校验 `OK`、版本与核心服务状态（`aginx-svc list`）、`baize-hwcheck --markdown` 实测摘要、以及救砖/下一步提示。
