//! Native sandboxed Shopping Assistant tools for `aginx-agent`, delegating to `/var/bin/aginx-shop`.
//!
//! Security boundary:
//! - Agent can check account binding status, search & compare products across JD / Taobao / Tmall,
//!   inspect product specs/prices, sync cart & orders, manage price watches, and prepare an
//!   owner-confirmed `PurchaseDraft` (`shop_prepare_buy`).
//! - Agent can NEVER execute checkout or payment directly (`buy-execute` is strictly owner-tap
//!   only on the Pixel 5「购物」mini-app, stopping at the cashier payment QR code!).

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use tokio::process::Command;

use crate::workspace::Workspace;

const SHOP_TIMEOUT_SECS: u64 = 90;
const SHOP_OUTPUT_CAP_BYTES: usize = 20 * 1024;

const STRIPPED_VARS: &[&str] = &[
    "BAIZE_LLM_API_KEY",
    "AGINXBRAIN_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GROK_API_KEY",
    "AGINX_RELAY_SECRET",
    "AGINX_JWT_SECRET",
    "AGINX_SECRET_TOKEN",
    "BAIZE_MAIL_AUTH_CODE",
    "BAIZE_GZH_APP_SECRET",
];

fn shop_tools_allowed(ws: &Workspace) -> bool {
    ws.agent_id == "system"
        || ws.policy.api_legs.iter().any(|l| l == "shop")
        || ws.policy.api_tools.iter().any(|t| t.starts_with("shop_"))
}

fn shop_bin_path() -> PathBuf {
    if let Ok(p) = std::env::var("AGINX_SHOP_BIN")
        && !p.trim().is_empty()
    {
        return PathBuf::from(p);
    }
    for cand in ["/var/bin/aginx-shop", "/usr/bin/aginx-shop"] {
        if std::path::Path::new(cand).is_file() {
            return PathBuf::from(cand);
        }
    }
    PathBuf::from("aginx-shop")
}

fn fn_schema(name: &str, description: &str, parameters: Value) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": name,
            "description": description,
            "parameters": parameters,
        }
    })
}

pub fn shop_tool_definitions(ws: &Workspace) -> Vec<Value> {
    if !shop_tools_allowed(ws) {
        return Vec::new();
    }
    vec![
        fn_schema(
            "shop_overview",
            "查看京东与淘宝/天猫的账号绑定状态、待确认购买单、购物车缓存、近期订单与降价盯盘列表。",
            json!({ "type": "object", "properties": {} }),
        ),
        fn_schema(
            "shop_search",
            "在已登录的京东与/或淘宝天猫搜索在售商品，返回实时标题、价格、自营/天猫标识、店铺、评价数与 SKU ID，用于比价选品。",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "商品关键词，如「心相印抽纸 24包」" },
                    "platform": { "type": "string", "enum": ["all", "jd", "taobao"], "description": "搜索平台，默认 all" },
                    "limit": { "type": "integer", "description": "每平台返回条数（1-15，默认 6）" }
                },
                "required": ["query"]
            }),
        ),
        fn_schema(
            "shop_detail",
            "打开京东或淘宝/天猫商品详情页，读取实时到手价、库存、店铺名与可选规格列表。",
            json!({
                "type": "object",
                "properties": {
                    "platform": { "type": "string", "enum": ["jd", "taobao"] },
                    "sku_or_url": { "type": "string", "description": "商品 SKU ID 或完整商品链接" }
                },
                "required": ["platform", "sku_or_url"]
            }),
        ),
        fn_schema(
            "shop_cart",
            "查看或向京东/淘宝购物车添加商品（action: list | add）。",
            json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "add"] },
                    "platform": { "type": "string", "enum": ["all", "jd", "taobao"] },
                    "sku_or_url": { "type": "string", "description": "action=add 时必填商品 SKU 或链接" },
                    "qty": { "type": "integer", "description": "数量（默认 1）" }
                },
                "required": ["action"]
            }),
        ),
        fn_schema(
            "shop_orders",
            "同步并查询京东和淘宝/天猫的近期订单及发货/物流状态。",
            json!({
                "type": "object",
                "properties": {
                    "platform": { "type": "string", "enum": ["all", "jd", "taobao"] }
                }
            }),
        ),
        fn_schema(
            "shop_prepare_buy",
            "为主人拟定一张待确认购买单（推送到手机「购物」小程序等待主人一键确认下单并生成支付二维码；白泽绝不会绕过主人直接付款）。",
            json!({
                "type": "object",
                "properties": {
                    "platform": { "type": "string", "enum": ["jd", "taobao"] },
                    "sku": { "type": "string", "description": "商品 SKU ID 或链接" },
                    "title": { "type": "string", "description": "商品标题" },
                    "spec": { "type": "string", "description": "可选：规格/颜色/容量" },
                    "qty": { "type": "integer", "description": "购买数量（1-99，默认 1）" },
                    "price": { "type": "string", "description": "单价，如 39.90" },
                    "reason": { "type": "string", "description": "推荐与比价理由（一句话）" }
                },
                "required": ["platform", "sku", "title"]
            }),
        ),
        fn_schema(
            "shop_watch",
            "添加或移除商品降价监控（action: add | remove）。",
            json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["add", "remove"] },
                    "platform": { "type": "string", "enum": ["jd", "taobao"] },
                    "sku": { "type": "string" },
                    "title": { "type": "string" },
                    "target_price": { "type": "string", "description": "目标提醒价" },
                    "current_price": { "type": "string" },
                    "id": { "type": "string", "description": "action=remove 时填写盯盘项 ID" }
                },
                "required": ["action"]
            }),
        ),
    ]
}

async fn run_shop_cli(ws: &Workspace, args: &[String]) -> Result<String> {
    let bin = shop_bin_path();
    let mut cmd = Command::new(&bin);
    cmd.arg("--home").arg(&ws.home_dir).args(args);
    for var in STRIPPED_VARS {
        cmd.env_remove(var);
    }
    let out = tokio::time::timeout(Duration::from_secs(SHOP_TIMEOUT_SECS), cmd.output())
        .await
        .map_err(|_| anyhow!("aginx-shop 执行超时（>{SHOP_TIMEOUT_SECS}s）"))?
        .map_err(|e| anyhow!("无法启动 {}: {e}", bin.display()))?;

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        let msg = if !stderr.trim().is_empty() {
            stderr.trim()
        } else {
            stdout.trim()
        };
        bail!("aginx-shop 失败: {}", clip_utf8(msg, 1200));
    }
    Ok(clip_utf8(stdout.trim(), SHOP_OUTPUT_CAP_BYTES))
}

fn clip_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n...[truncated]", &s[..end])
}

pub async fn try_execute_shop_tool(
    ws: &Workspace,
    name: &str,
    args: &Value,
) -> Result<Option<String>> {
    if !name.starts_with("shop_") {
        return Ok(None);
    }
    if !shop_tools_allowed(ws) {
        bail!("PermissionDenied: agent '{}' is not authorized for {name}", ws.agent_id);
    }
    let cli_args: Vec<String> = match name {
        "shop_overview" => vec!["overview".into()],
        "shop_search" => {
            let q = args
                .get("query")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow!("missing 'query'"))?;
            let p = args.get("platform").and_then(|v| v.as_str()).unwrap_or("all");
            let lim = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(6).clamp(1, 15);
            vec![
                "search".into(),
                "--platform".into(),
                p.into(),
                "--limit".into(),
                lim.to_string(),
                q.into(),
            ]
        }
        "shop_detail" => {
            let p = args.get("platform").and_then(|v| v.as_str()).unwrap_or("jd");
            let sku = args
                .get("sku_or_url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'sku_or_url'"))?;
            vec!["detail".into(), p.into(), sku.into()]
        }
        "shop_cart" => {
            let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("list");
            let p = args.get("platform").and_then(|v| v.as_str()).unwrap_or("all");
            if act == "add" {
                let sku = args
                    .get("sku_or_url")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("missing 'sku_or_url'"))?;
                let qty = args.get("qty").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 99);
                vec![
                    "cart-add".into(),
                    p.into(),
                    sku.into(),
                    "--qty".into(),
                    qty.to_string(),
                ]
            } else {
                vec!["cart".into(), "--platform".into(), p.into()]
            }
        }
        "shop_orders" => {
            let p = args.get("platform").and_then(|v| v.as_str()).unwrap_or("all");
            vec!["orders".into(), "--platform".into(), p.into()]
        }
        "shop_prepare_buy" => {
            let p = args.get("platform").and_then(|v| v.as_str()).unwrap_or("jd");
            let sku = args
                .get("sku")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("missing 'sku'"))?;
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let spec = args.get("spec").and_then(|v| v.as_str()).unwrap_or("");
            let qty = args.get("qty").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 99);
            let price = args.get("price").and_then(|v| v.as_str()).unwrap_or("");
            let reason = args.get("reason").and_then(|v| v.as_str()).unwrap_or("");
            vec![
                "buy-prepare".into(),
                "--platform".into(),
                p.into(),
                "--sku".into(),
                sku.into(),
                "--title".into(),
                title.into(),
                "--spec".into(),
                spec.into(),
                "--qty".into(),
                qty.to_string(),
                "--price".into(),
                price.into(),
                "--reason".into(),
                reason.into(),
            ]
        }
        "shop_watch" => {
            let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("add");
            if act == "remove" {
                let id = args
                    .get("id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("missing 'id'"))?;
                vec!["watch-remove".into(), id.into()]
            } else {
                let p = args.get("platform").and_then(|v| v.as_str()).unwrap_or("jd");
                let sku = args
                    .get("sku")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("missing 'sku'"))?;
                let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let tp = args
                    .get("target_price")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("missing 'target_price'"))?;
                let cp = args.get("current_price").and_then(|v| v.as_str()).unwrap_or("");
                vec![
                    "watch-add".into(),
                    "--platform".into(),
                    p.into(),
                    "--sku".into(),
                    sku.into(),
                    "--title".into(),
                    title.into(),
                    "--target-price".into(),
                    tp.into(),
                    "--current-price".into(),
                    cp.into(),
                ]
            }
        }
        _ => return Ok(None),
    };
    let out = run_shop_cli(ws, &cli_args).await?;
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop_tools_expose_only_to_authorized_workspaces_and_never_autonomous_pay() {
        let dir = std::env::temp_dir().join(format!("baize-shop-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("workflows/other")).unwrap();

        let sys_ws = Workspace::load(&dir, "system");
        let defs = shop_tool_definitions(&sys_ws);
        assert!(defs.iter().any(|d| d["function"]["name"] == "shop_prepare_buy"));
        // Safety invariant: Agent must NEVER have a direct buy-execute / pay tool!
        assert!(!defs.iter().any(|d| {
            let n = d["function"]["name"].as_str().unwrap_or("");
            n.contains("execute") || n.contains("pay")
        }));

        let other_ws = Workspace::load(&dir, "other");
        assert!(shop_tool_definitions(&other_ws).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
