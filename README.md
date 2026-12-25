# baize · 白泽

**Agent 版的 Omarchy**——一个人的数字化身，也是一套为 Agent 而生、跨硬件自适应的开箱即用个人操作系统。

机器是它的身体（可换），大模型是它的算力（可换），**`/home` 里的记忆、能力与为你长出的界面是它（不可换）**。
- **装在手机里** → 自研极简原生界面（豆包手机形态），且界面即数据（`/home/ui/`），底层 Agent 可按你的习惯直接生成与热改，**千人千面**。
- **装在黑盒里** → 零图形开销的统一终端（CLI / TUI + 微信 / 电话 / `agent://`）。

## 仓库组成

| 路径 | 是什么 |
|---|---|
| `bin/baize*` | 人格核与夜巡命令：`baize <day\|night\|harvest\|gate\|adopt\|k>`（纯 `sh` + `jq`） |
| `home/` · `seed/` | 本地人格树与新机出生种子（`AGENTS.md` / `knowledge/` / `MEMORY.md` / `history/`；`traces/` 与 `sessions/` 永不入公开仓） |
| `system/` | 机身平台源码（Rust workspace：`aginx-agent` 原生内核规划、`term`/`voice` 自研壳底盘、`hwd`/`router`/`channels`/`api`/`pkg`/`update` 等、`devices/`、`rootfs/`、`pkgs/`） |
| `check.sh` | 宿主机绿门：正典体检 + 合成日心跳（stub） |

## 文档三树

对人 / 对 agent / 对系统——三入口，禁止混装：

| 树 | 入口 | 受众 | 放什么 |
|----|------|------|--------|
| **对 agent** | [`AGENTS.md`](AGENTS.md)（仓规）+ [`home/AGENTS.md`](home/AGENTS.md)（人格）+ [`home/knowledge/`](home/knowledge/) | 干活的 agent | 工程纪律、测试门、正典；安装全文见 [`manual/01-install.md`](manual/01-install.md) |
| **对系统** | [`docs/README.md`](docs/README.md) | 改机身 / 读架构 | 五层架构、`PRODUCT`、`DESIGN`、`NATIVE-AGENT`、`SHELL`、`SELF-EVOLUTION`；源码入口见 [`system/README.md`](system/README.md) |
| **对人** | [`manual/README.md`](manual/README.md) | 主人 | 手机日常使用与黑盒三触点；**禁止**机身内幕 |
