//! Local state persistence under `/home/shop/` (mode `0600`).
//!
//! Stores non-secret account summaries, cached search/cart/orders snapshots,
//! owner-approved purchase drafts, and price-watch items. Raw cookies live inside
//! `diting`'s named persistent account store (`shop_jd` / `shop_taobao`) and are
//! never echoed into logs or LLM-visible files.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

pub const MAX_DRAFTS: usize = 60;
pub const MAX_WATCH_ITEMS: usize = 50;

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Jd,
    Taobao,
}

impl Platform {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "jd" | "jingdong" | "京东" => Ok(Self::Jd),
            "taobao" | "tb" | "tmall" | "淘宝" | "天猫" | "淘宝天猫" => Ok(Self::Taobao),
            other => bail!("不支持的购物平台「{other}」，目前支持 jd（京东）、taobao（淘宝/天猫）"),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Jd => "jd",
            Self::Taobao => "taobao",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Jd => "京东",
            Self::Taobao => "淘宝/天猫",
        }
    }

    pub fn diting_account(self) -> &'static str {
        match self {
            Self::Jd => "shop_jd",
            Self::Taobao => "shop_taobao",
        }
    }

    pub fn home_url(self) -> &'static str {
        match self {
            Self::Jd => "https://home.jd.com/",
            Self::Taobao => "https://i.taobao.com/my_taobao.htm",
        }
    }

    pub fn login_url(self) -> &'static str {
        match self {
            Self::Jd => "https://passport.jd.com/new/login.aspx",
            Self::Taobao => "https://login.taobao.com/havanaone/login/login.htm?bizName=taobao",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShopAccount {
    pub platform: Platform,
    pub label: String,
    pub diting_account: String,
    /// `unlinked` | `qr_pending` | `linked` | `expired`
    pub status: String,
    #[serde(default)]
    pub nickname: String,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub cookie_count: usize,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub last_error: String,
}

impl ShopAccount {
    pub fn default_for(platform: Platform) -> Self {
        Self {
            platform,
            label: platform.label().to_string(),
            diting_account: platform.diting_account().to_string(),
            status: "unlinked".to_string(),
            nickname: String::new(),
            session_id: String::new(),
            cookie_count: 0,
            updated_at: 0,
            last_error: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductItem {
    pub platform: Platform,
    pub sku_id: String,
    pub title: String,
    pub price: String,
    #[serde(default)]
    pub shop_name: String,
    #[serde(default)]
    pub comments: String,
    #[serde(default)]
    pub self_operated: bool,
    #[serde(default)]
    pub image_url: String,
    pub url: String,
    #[serde(default)]
    pub fetched_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CartItem {
    pub platform: Platform,
    #[serde(default)]
    pub sku_id: String,
    pub title: String,
    #[serde(default)]
    pub spec: String,
    #[serde(default)]
    pub price: String,
    #[serde(default = "default_qty")]
    pub qty: u32,
    #[serde(default)]
    pub checked: bool,
    #[serde(default)]
    pub shop_name: String,
    #[serde(default)]
    pub url: String,
}

fn default_qty() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderItem {
    pub platform: Platform,
    pub order_id: String,
    pub status: String,
    pub title: String,
    #[serde(default)]
    pub total_price: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub logistics: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseDraft {
    pub id: String,
    pub platform: Platform,
    pub sku_id: String,
    pub title: String,
    #[serde(default)]
    pub spec: String,
    pub qty: u32,
    #[serde(default)]
    pub unit_price: String,
    #[serde(default)]
    pub estimated_total: String,
    pub url: String,
    #[serde(default)]
    pub reason: String,
    /// `pending_confirm` | `cart_added` | `awaiting_pay` | `paid` | `cancelled` | `failed`
    pub status: String,
    #[serde(default)]
    pub pay_qr_data_url: Option<String>,
    #[serde(default)]
    pub order_id: Option<String>,
    #[serde(default)]
    pub checkout_note: String,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchItem {
    pub id: String,
    pub platform: Platform,
    pub sku_id: String,
    pub title: String,
    pub target_price: String,
    #[serde(default)]
    pub current_price: String,
    pub url: String,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShopState {
    #[serde(default)]
    pub accounts: Vec<ShopAccount>,
    #[serde(default)]
    pub cart: Vec<CartItem>,
    #[serde(default)]
    pub orders: Vec<OrderItem>,
    #[serde(default)]
    pub drafts: Vec<PurchaseDraft>,
    #[serde(default)]
    pub watchlist: Vec<WatchItem>,
    #[serde(default)]
    pub last_cart_sync: u64,
    #[serde(default)]
    pub last_orders_sync: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShopOverview {
    pub accounts: Vec<ShopAccount>,
    pub cart: Vec<CartItem>,
    pub orders: Vec<OrderItem>,
    pub drafts: Vec<PurchaseDraft>,
    pub watchlist: Vec<WatchItem>,
    pub pending_drafts: usize,
    pub last_cart_sync: u64,
    pub last_orders_sync: u64,
}

pub fn shop_root(home: &Path) -> PathBuf {
    home.join("shop")
}

fn state_path(home: &Path) -> PathBuf {
    shop_root(home).join("state.json")
}

pub fn load_state(home: &Path) -> ShopState {
    let mut st: ShopState = fs::read_to_string(state_path(home))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    ensure_default_accounts(&mut st);
    st
}

pub fn ensure_default_accounts(st: &mut ShopState) {
    for p in [Platform::Jd, Platform::Taobao] {
        if !st.accounts.iter().any(|a| a.platform == p) {
            st.accounts.push(ShopAccount::default_for(p));
        }
    }
    st.accounts.sort_by_key(|a| match a.platform {
        Platform::Jd => 0,
        Platform::Taobao => 1,
    });
}

pub fn save_state(home: &Path, st: &mut ShopState) -> Result<()> {
    ensure_default_accounts(st);
    if st.drafts.len() > MAX_DRAFTS {
        st.drafts.truncate(MAX_DRAFTS);
    }
    if st.watchlist.len() > MAX_WATCH_ITEMS {
        st.watchlist.truncate(MAX_WATCH_ITEMS);
    }
    let root = shop_root(home);
    fs::create_dir_all(&root)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&root, fs::Permissions::from_mode(0o700));
    }
    let dst = state_path(home);
    let tmp = dst.with_extension("json.tmp");
    let data = serde_json::to_vec_pretty(st)?;
    fs::write(&tmp, data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &dst)?;
    Ok(())
}

pub fn account_mut(st: &mut ShopState, platform: Platform) -> &mut ShopAccount {
    ensure_default_accounts(st);
    st.accounts
        .iter_mut()
        .find(|a| a.platform == platform)
        .expect("default account exists")
}

pub fn build_overview(st: &ShopState) -> ShopOverview {
    let pending_drafts = st
        .drafts
        .iter()
        .filter(|d| matches!(d.status.as_str(), "pending_confirm" | "awaiting_pay"))
        .count();
    ShopOverview {
        accounts: st.accounts.clone(),
        cart: st.cart.clone(),
        orders: st.orders.clone(),
        drafts: st.drafts.clone(),
        watchlist: st.watchlist.clone(),
        pending_drafts,
        last_cart_sync: st.last_cart_sync,
        last_orders_sync: st.last_orders_sync,
    }
}
