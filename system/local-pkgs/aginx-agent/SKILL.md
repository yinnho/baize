# aginx-agent

L1 三态一体原生 Agent 内核与 L3 终端壳（`system/crates/agent`，musl 全静态单件）。

- **真身**：`/var/lib/aginx/pkgfiles/aginx-agent/bin/aginx-agent`；命令面 `/var/bin/aginx-agent`（symlink）。
- **常驻服务（`aginx-svcd` 单元）**：装包自动落 `/var/lib/aginx/units/aginx-agent.toml` 并 `aginx-svc reload`，拉起 `aginx-agent serve --socket /run/aginx-agent.sock --home /home`。
- **网络面**：仅监听本机 Unix Domain Socket（`/run/aginx-agent.sock`），**零 TCP 入站端口**，不扩 `aginx-netgate` 监听清单。
- **凭据隔离**：`AGINXBRAIN_API_KEY` 优先向 `aginx-secretd` 请求（`secret.policy` 的 `brain.primary` 放行）；第三方渠道凭据（如 `weixin-oa:*`）仍由 `aginx-api` 子进程独占，本内核零接触。

## 常用子命令

| 命令 | 作用 |
|---|---|
| `aginx-agent doctor` | 自检 `/home`、Harness 当前快照、`quality.jsonl` 计数、`hwd` 硬件形态（`phone`/`terminal`）与 `aginxbrain` 配置 |
| `aginx-agent chat` | 启动 L3 交互式终端壳（优先连 UDS 守护，支持 `/home/ui/` 主题、卡片、快捷动作与热重载） |
| `aginx-agent run <prompt>` | 单发执行一轮对话与工具闭环（供 cron / 脚本调用） |
| `aginx-agent research [--rounds N]` | 运行空闲探索态（收割 `/home/research/*/agenda.toml` 与 `type: gap` 知识缺口，受日预算闸约束） |
| `aginx-agent evolve [--apply]` | 运行进化态（默认 `--dry-run` 只评不改；`--apply` 需过白名单硬门 + `judge != synth` 零回归才打快照采纳） |
| `aginx-agent snapshot / snapshots / rollback` | 手动打 Harness 快照、查看快照链或一键回滚到父代快照 |

## 上机验收

1. 服务存活：`aginx-svc status aginx-agent` 显示 running，且 `/run/aginx-agent.sock` 存在。
2. 自检通过：`aginx-agent doctor` 输出正确机型与 `shell=phone` 或 `shell=terminal` 且 `api_key_set=true`。
3. 零扩口门：`aginx-netgate check`（或 `baize gate`）全绿。

## 回滚

`aginx-pkg rollback aginx-agent`；`/home` 人格、会话、研究、经验与 Harness 快照不受包装卸影响。
