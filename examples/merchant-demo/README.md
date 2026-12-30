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

## 快速试跑（本机 · 真 SSL/TLS）

`agent://` 协议统一强制 SSL/TLS（默认端口 `8443`）。生产公网直接放标准 CA / Let's Encrypt 证书；本机试跑可先签一张带 `SAN=DNS:localhost,IP:127.0.0.1` 的自签证书：

```bash
# 1. 在 baize/system 下编译原生网关与客户端
cd system && cargo build --release -p aginx-gateway -p aginx-cli

# 2. 为本机联调生成本地 CA + 服务端证书（生产请直接用 Let's Encrypt / 正式 CA 证书并将 host 改为 0.0.0.0）
mkdir -p ../examples/merchant-demo/tls
openssl req -x509 -newkey rsa:2048 -nodes \
  -keyout ../examples/merchant-demo/tls/ca-key.pem \
  -out ../examples/merchant-demo/tls/ca.pem \
  -days 30 -subj "/CN=Baize Local Dev CA" \
  -addext "basicConstraints=critical,CA:TRUE" \
  -addext "keyUsage=critical,keyCertSign,cRLSign"
openssl req -newkey rsa:2048 -nodes \
  -keyout ../examples/merchant-demo/tls/key.pem \
  -out ../examples/merchant-demo/tls/server.csr \
  -subj "/CN=localhost"
openssl x509 -req -in ../examples/merchant-demo/tls/server.csr \
  -CA ../examples/merchant-demo/tls/ca.pem \
  -CAkey ../examples/merchant-demo/tls/ca-key.pem -CAcreateserial \
  -out ../examples/merchant-demo/tls/cert.pem -days 30 \
  -extfile <(printf "basicConstraints=CA:FALSE\nkeyUsage=digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:localhost,IP:127.0.0.1\n")

# 3. 启动示例商号网关（强制 TLS :8443）
(cd ../examples/merchant-demo && AGINX_DATA_DIR="$(pwd)" \
  ../../system/target/release/aginx-gateway -c ./gateway.toml)

# 4. 用 agc 查公开商号名片（免鉴权只读，严格校验 TLS 证书链）
./target/release/agc --ca-cert ../examples/merchant-demo/tls/ca.pem \
  --describe agent://localhost/shop

# 5. 自动领单户 scoped token 并测试对话 + 下单确认卡
./target/release/agc --ca-cert ../examples/merchant-demo/tls/ca.pem \
  agent://localhost/shop --request-access baize-phone
./target/release/agc --ca-cert ../examples/merchant-demo/tls/ca.pem \
  agent://localhost/shop "帮我准备一箱牛奶的极速达订单"
```

## 卡片确认回执与主动通知（ACP v1.1）

1. **卡片确认**：当白泽机主在原生确认卡点击「确认下单」后，客户端校验未过期且未重复提交，通过 `session/prompt` 附带 `cardAction`；`aginx-gateway` 核验 `cardId` 归属与防重放后向后端注入 `BAIZE_CARD_ACTION`（JSON）、`BAIZE_PRINCIPAL`、`BAIZE_AGENT_ID`、`AGINX_DATA_DIR`。`shop.py` 读取后输出 `status_notice` 确认回执卡。
2. **主动通知**：后端仅需向 `<AGINX_DATA_DIR>/events/<agent_id>/broadcast.jsonl`（或 `principal-<p>.jsonl`）追加一行 JSON 事件（含 `id` / `ts` / `kind` / `title` / `summary` / 可选 `card`），白泽端建木后台并发轮询器通过出站 `events/poll`（带游标去重与防刷屏上限）自动入库并推送提醒，手机端零监听端口。

## 根注册局 + 多 Alexa 策展黄页试跑（`baize-registry`）

```bash
# 1. 启动根注册局（自动生成 Ed25519 根密钥对，向所有已订阅黄页中心推送注册凭证）
cargo run --release -p baize-registry -- root --listen 127.0.0.1:8700 --data-dir /tmp/baize-root --skip-live-probe

# 2. 获取根公钥，并用它启动一个或多个独立的 Alexa 策展黄页中心（审核员无法绕过根签名乱塞未注册商号）
ROOT_PUB=$(curl -s http://127.0.0.1:8700/api/v1/root/pubkey | jq -r .rootPubkey)
cargo run --release -p baize-registry -- directory \
  --listen 127.0.0.1:8701 --data-dir /tmp/baize-dir-foodie \
  --directory-id foodie-gz --directory-name "广州探店黄页" \
  --root-pubkey "$ROOT_PUB" --curator-token "my-curator-secret" \
  --root-url http://127.0.0.1:8700
```

## 小商户白泽手机零域名开店（`merchant_clerk` 沙箱）

一台无公网 IP 的白泽手机即可直接开外卖/社区商号：
1. 在 `/home/shop/` 放 `SHOP.md`（营业时间/配送范围）与 `menu.json`（菜单单价与库存）；
2. `/etc/aginx/config.toml` 的 `[relay]` 打开 `public_merchant = true`（经中继自带正规 SSL/TLS 暴露 `agent://<shop-id>.relay.aginx.net/shop`）；
3. 商号分身指向原生内核 `uds_agent = "merchant_clerk"`——店小二仅能看菜单、出确认卡并提醒店主，完全隔离店主私人记忆、短信与相册。

## 地推 5 分钟一键搬店（`baize-registry import-shop`）

黄页地推人员进店部署商号盒子时，支持从**美团 / 饿了么 / 淘宝 / 京东 / 抖音**或纸质菜单一键生成全套 `/home/shop/`、`baize.app.v1` 点单小程序、`gateway-merchant.toml` 与打印级双码桌贴 `poster.html`：

```bash
# 方式 1（最稳·0风控）：导入商家后台导出的 CSV / JSON 商品表，并一键注册根注册局
baize-registry import-shop \
  --shop-dir /home/shop \
  --title "老张牛肉面" --city "深圳" --category food \
  --from-file ./meituan_export.csv \
  --directory-id sz-food-alexa \
  --directory-join-url "https://food.sz.example/join" \
  --agent-uri "agent://noodle.example.com:8443/merchant_clerk" \
  --register-root "https://root.baize.example"

# 方式 2：商家在本地 diting 窗口扫码登录自家后台（美团/饿了么/千牛/京麦/抖音来客）后直导
baize-registry import-shop --shop-dir /home/shop --platform meituan --diting-session <session_id>

# 方式 3：墙面纸质菜单拍照一键结构化入库（需配置 BAIZE_LLM_API_KEY）
baize-registry import-shop --shop-dir /home/shop --title "巷口小面" --from-menu-photo ./menu.jpg
```

## 任何一台白泽机一键兼任「种子运营商」（`baize-registry operator`）

**不必自建黄页**：任何一台已装好白泽的手机或 ARM 小盒子，运行一条命令即可把本机订阅的好黄页共享给亲友、邻里或私域粉丝（微信扫 `/join` 即用；单机承载量与每日配额完全由机主自定，绝不干扰机主私人隐私与熟人 `direct` 会话）：

```bash
baize-registry operator \
  --listen 0.0.0.0:8443 --tls-cert /etc/aginx/tls/server.crt --tls-key /etc/aginx/tls/server.key \
  --home-dir /home \
  --operator-id geek-seed-01 --brand-name "我的白泽种子站" \
  --admin-token "$OPERATOR_ADMIN_TOKEN" \
  --max-sessions 0 --daily-turns-limit 30
```

- 普通人微信扫 `https://<本机域名>/join` → 长按确认 → 5 秒内挂入内核硬隔离多租户沙箱 `directory_concierge`；
- 机主可随时查看在线私域（`GET /api/v1/operator/users`）或一键吊销异常客人（`POST /api/v1/operator/users/revoke`）；
- 客人购入自己的白泽机时，可自助导出 `baize.seed.export.v1`（`concierge_export_my_seed` 或 `GET /api/v1/operator/export?user=<uid>`）无缝迁走常点商号与偏好，变成下一颗种子！

（若黄页方想同机兼任运营商，也可直接在 `baize-registry directory` 上加 `--concierge-weixin-dir /home/channels/weixin`。）
