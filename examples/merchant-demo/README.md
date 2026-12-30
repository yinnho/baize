# Baize 商号（Merchant Agent）5 分钟参考模板

只需一份 `aginx-gateway` 二进制 + 两份 TOML + 任意语言的业务脚本，就能把商店/外卖/社区服务接入白泽 OS 的「商号」一码双态生态：
- **建木商号**：用户扫码即连入建木「商号」，支持自然语言/白泽代办询价、备单并弹出不可伪造的原生确认卡、以及出站拉取主动通知；
- **配套桌面应用（可选）**：在 `[card].app_manifest_url` 填上 `baize.app.v1` 清单地址，用户点一下即可同时固定为桌面图形 App。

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
