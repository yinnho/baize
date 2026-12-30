# Baize 商号（Merchant Agent）5 分钟参考模板

只需一份 `aginx-gateway` 二进制 + 两份 TOML + 任意语言的业务脚本，就能把商店/外卖/社区服务接入白泽 OS 的「商号」一码双态生态：
- **建木商号**：用户扫码即连入建木「商号」，支持自然语言/白泽代办询价、备单并弹出不可伪造的原生确认卡（`BAIZE_CARD_ACTION` 强校验回执）、以及出站拉取主动通知（`events/poll`）；
- **配套桌面应用（可选）**：在 `[card].app_manifest_url` 填上 `baize.app.v1` 清单地址，用户点一下即可同时固定为桌面图形 App（本目录 `app/{app.json,index.html}` 即为一个完整双态配套微应用）。

## 目录结构

```text
examples/merchant-demo/
├── gateway.toml              # 商号网关配置（auto_approve_agents 强硬锁 + 限流）
├── agents/shop/
│   ├── aginx.toml            # 商号名片 [card] + 命令路由配置
│   └── shop.py               # 演示业务：菜单卡片 / 备单确认卡 / BAIZE_CARD_ACTION 回执 / 写 events/shop/broadcast.jsonl
└── app/
    ├── app.json              # baize.app.v1 配套桌面应用清单
    └── index.html            # 配套可视化选购微应用（复用原生 baize.jianmuOpenChat）
```

## 快速试跑（本机）

```bash
# 1. 在 baize/system 下编译原生网关与客户端
cd system && cargo build --release -p aginx-gateway -p aginx-cli

# 2. 启动示例商号网关（生产公网请配置 tls_cert + tls_key 并用 agents:// 协议）
AGINX_DATA_DIR="$(pwd)/../examples/merchant-demo" \
  ./target/release/aginx-gateway -c ../examples/merchant-demo/gateway.toml

# 3. 用 agc 查公开商号名片（免鉴权只读）
./target/release/agc --describe agent://127.0.0.1:8866/shop

# 4. 自动领单户 scoped token 并测试对话 + 下单确认卡
./target/release/agc agent://127.0.0.1:8866/shop --request-access baize-phone
./target/release/agc agent://127.0.0.1:8866/shop "帮我准备一箱牛奶的极速达订单"
```

## 卡片确认回执与主动通知（ACP v1.1）

1. **卡片确认**：当白泽机主在原生确认卡点击「确认下单」后，客户端通过 `session/prompt` 附带 `cardAction`；`aginx-gateway` 自动向后端注入环境变量 `BAIZE_CARD_ACTION`（JSON）、`BAIZE_PRINCIPAL`、`BAIZE_AGENT_ID`、`AGINX_DATA_DIR`。`shop.py` 读取后输出 `status_notice` 确认回执卡。
2. **主动通知**：后端仅需向 `<AGINX_DATA_DIR>/events/<agent_id>/broadcast.jsonl`（或 `principal-<p>.jsonl`）追加一行 JSON 事件（含 `id` / `ts` / `kind` / `title` / `summary` / 可选 `card`），白泽端建木后台轮询器通过出站 `events/poll`（带游标去重）自动入库并推送提醒，手机端零监听端口。
