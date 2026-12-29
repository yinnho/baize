//! `aginx-shop` — On-device Shopping Assistant engine for `baize` (JD + Taobao/Tmall).
//!
//! Runs 100% locally via Pixel 5's own `diting` browser engine (`http://127.0.0.1:8089`)
//! with named persistent account storage (`shop_jd`, `shop_taobao`), zero Chromium,
//! and strict owner-confirmation gates before placing any order or generating a pay QR.

pub mod diting;
pub mod engine;
pub mod qr;
pub mod store;

pub use engine::{
    add_to_cart, cancel_purchase_draft, execute_purchase_draft, fetch_product_detail,
    import_account_cookies, logout_account, overview_json, poll_qr_login, prepare_purchase_draft,
    search_products, start_qr_login, sync_cart, sync_orders, watch_add, watch_remove,
};
pub use store::{
    CartItem, OrderItem, Platform, ProductItem, PurchaseDraft, ShopAccount, ShopOverview, WatchItem,
};
