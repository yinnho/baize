//! Jailed OS-level host RPC handlers for the built-in 购物助手 (`app-shop`) mini-app.
//!
//! Only `session == "app-shop"` may invoke `shop_*` RPCs (enforced by `diting_rpc.rs`).

use std::path::Path;

use aginx_shop::store::Platform;
use aginx_shop::{
    add_to_cart, cancel_purchase_draft, execute_purchase_draft, fetch_product_detail,
    import_account_cookies, logout_account, overview_json, poll_qr_login, prepare_purchase_draft,
    search_products, start_qr_login, sync_cart, sync_orders, watch_add, watch_remove,
};
use serde_json::{json, Value};

fn log_shop_err(op: &str, err: impl std::fmt::Display) -> String {
    let msg = err.to_string();
    eprintln!("aginx-term: shop_host {op} failed: {msg}");
    msg
}

pub fn shop_overview(home: &Path) -> Value {
    overview_json(home)
}

pub fn shop_qr(home: &Path, platform: &str, force: bool) -> Result<Value, String> {
    let p = Platform::parse(platform).map_err(|e| log_shop_err("qr", e))?;
    start_qr_login(home, p, force).map_err(|e| log_shop_err("qr", e))
}

pub fn shop_poll(home: &Path, platform: &str) -> Result<Value, String> {
    let p = Platform::parse(platform).map_err(|e| log_shop_err("poll", e))?;
    poll_qr_login(home, p).map_err(|e| log_shop_err("poll", e))
}

pub fn shop_import(home: &Path, platform: &str, input: &str) -> Result<Value, String> {
    let p = Platform::parse(platform).map_err(|e| log_shop_err("import", e))?;
    import_account_cookies(home, p, input).map_err(|e| log_shop_err("import", e))
}

pub fn shop_logout(home: &Path, platform: &str) -> Result<Value, String> {
    let p = Platform::parse(platform).map_err(|e| log_shop_err("logout", e))?;
    logout_account(home, p).map_err(|e| log_shop_err("logout", e))
}

pub fn shop_search(
    home: &Path,
    platform: &str,
    query: &str,
    limit: usize,
) -> Result<Value, String> {
    search_products(home, platform, query, limit).map_err(|e| log_shop_err("search", e))
}

pub fn shop_detail(home: &Path, platform: &str, sku_or_url: &str) -> Result<Value, String> {
    let p = Platform::parse(platform).map_err(|e| log_shop_err("detail", e))?;
    fetch_product_detail(home, p, sku_or_url).map_err(|e| log_shop_err("detail", e))
}

pub fn shop_cart(home: &Path, platform: &str) -> Result<Value, String> {
    sync_cart(home, platform).map_err(|e| log_shop_err("cart", e))
}

pub fn shop_cart_add(
    home: &Path,
    platform: &str,
    sku_or_url: &str,
    qty: u32,
) -> Result<Value, String> {
    let p = Platform::parse(platform).map_err(|e| log_shop_err("cart_add", e))?;
    add_to_cart(home, p, sku_or_url, qty).map_err(|e| log_shop_err("cart_add", e))
}

pub fn shop_orders(home: &Path, platform: &str) -> Result<Value, String> {
    sync_orders(home, platform).map_err(|e| log_shop_err("orders", e))
}

#[allow(clippy::too_many_arguments)]
pub fn shop_buy_prepare(
    home: &Path,
    platform: &str,
    sku: &str,
    title: &str,
    spec: &str,
    qty: u32,
    price: &str,
    reason: &str,
) -> Result<Value, String> {
    let p = Platform::parse(platform).map_err(|e| log_shop_err("buy_prepare", e))?;
    let d = prepare_purchase_draft(home, p, sku, title, spec, qty, price, reason)
        .map_err(|e| log_shop_err("buy_prepare", e))?;
    serde_json::to_value(d).map_err(|e| log_shop_err("buy_prepare_ser", e))
}

pub fn shop_buy_execute(home: &Path, draft_id: &str, cart_only: bool) -> Result<Value, String> {
    let d = execute_purchase_draft(home, draft_id, cart_only)
        .map_err(|e| log_shop_err("buy_execute", e))?;
    serde_json::to_value(d).map_err(|e| log_shop_err("buy_execute_ser", e))
}

pub fn shop_buy_cancel(home: &Path, draft_id: &str) -> Result<Value, String> {
    let d = cancel_purchase_draft(home, draft_id).map_err(|e| log_shop_err("buy_cancel", e))?;
    serde_json::to_value(d).map_err(|e| log_shop_err("buy_cancel_ser", e))
}

pub fn shop_watch_add(
    home: &Path,
    platform: &str,
    sku: &str,
    title: &str,
    target_price: &str,
    current_price: &str,
) -> Result<Value, String> {
    let p = Platform::parse(platform).map_err(|e| log_shop_err("watch_add", e))?;
    let w = watch_add(home, p, sku, title, target_price, current_price)
        .map_err(|e| log_shop_err("watch_add", e))?;
    serde_json::to_value(w).map_err(|e| log_shop_err("watch_add_ser", e))
}

pub fn shop_watch_remove(home: &Path, id: &str) -> Result<Value, String> {
    let removed = watch_remove(home, id).map_err(|e| log_shop_err("watch_remove", e))?;
    Ok(json!({ "removed": removed, "id": id }))
}
