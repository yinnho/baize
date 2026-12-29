//! `aginx-shop` CLI — On-device Shopping Assistant (JD + Taobao/Tmall).

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use aginx_shop::store::Platform;
use aginx_shop::{
    add_to_cart, cancel_purchase_draft, execute_purchase_draft, fetch_product_detail,
    import_account_cookies, logout_account, overview_json, poll_qr_login, prepare_purchase_draft,
    search_products, start_qr_login, sync_cart, sync_orders, watch_add, watch_remove,
};

#[derive(Parser)]
#[command(name = "aginx-shop", about = "Baize Shopping Assistant (JD + Taobao/Tmall)")]
struct Cli {
    #[arg(long, default_value = "/home")]
    home: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    Overview,
    Qr {
        platform: String,
        #[arg(long)]
        force: bool,
    },
    Poll {
        platform: String,
    },
    Import {
        platform: String,
        #[arg(long)]
        input: String,
    },
    Logout {
        platform: String,
    },
    Search {
        #[arg(long, default_value = "all")]
        platform: String,
        query: String,
        #[arg(long, default_value_t = 8)]
        limit: usize,
    },
    Detail {
        platform: String,
        sku_or_url: String,
    },
    Cart {
        #[arg(long, default_value = "all")]
        platform: String,
    },
    CartAdd {
        platform: String,
        sku_or_url: String,
        #[arg(long, default_value_t = 1)]
        qty: u32,
    },
    Orders {
        #[arg(long, default_value = "all")]
        platform: String,
    },
    BuyPrepare {
        #[arg(long)]
        platform: String,
        #[arg(long)]
        sku: String,
        #[arg(long, default_value = "")]
        title: String,
        #[arg(long, default_value = "")]
        spec: String,
        #[arg(long, default_value_t = 1)]
        qty: u32,
        #[arg(long, default_value = "")]
        price: String,
        #[arg(long, default_value = "")]
        reason: String,
    },
    BuyExecute {
        draft_id: String,
        #[arg(long)]
        cart_only: bool,
    },
    BuyCancel {
        draft_id: String,
    },
    WatchAdd {
        #[arg(long)]
        platform: String,
        #[arg(long)]
        sku: String,
        #[arg(long, default_value = "")]
        title: String,
        #[arg(long)]
        target_price: String,
        #[arg(long, default_value = "")]
        current_price: String,
    },
    WatchRemove {
        id: String,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let home = &cli.home;
    let out = match cli.cmd {
        Cmd::Overview => overview_json(home),
        Cmd::Qr { platform, force } => start_qr_login(home, Platform::parse(&platform)?, force)?,
        Cmd::Poll { platform } => poll_qr_login(home, Platform::parse(&platform)?)?,
        Cmd::Import { platform, input } => {
            import_account_cookies(home, Platform::parse(&platform)?, &input)?
        }
        Cmd::Logout { platform } => logout_account(home, Platform::parse(&platform)?)?,
        Cmd::Search {
            platform,
            query,
            limit,
        } => search_products(home, &platform, &query, limit)?,
        Cmd::Detail {
            platform,
            sku_or_url,
        } => fetch_product_detail(home, Platform::parse(&platform)?, &sku_or_url)?,
        Cmd::Cart { platform } => sync_cart(home, &platform)?,
        Cmd::CartAdd {
            platform,
            sku_or_url,
            qty,
        } => add_to_cart(home, Platform::parse(&platform)?, &sku_or_url, qty)?,
        Cmd::Orders { platform } => sync_orders(home, &platform)?,
        Cmd::BuyPrepare {
            platform,
            sku,
            title,
            spec,
            qty,
            price,
            reason,
        } => serde_json::to_value(prepare_purchase_draft(
            home,
            Platform::parse(&platform)?,
            &sku,
            &title,
            &spec,
            qty,
            &price,
            &reason,
        )?)?,
        Cmd::BuyExecute {
            draft_id,
            cart_only,
        } => serde_json::to_value(execute_purchase_draft(home, &draft_id, cart_only)?)?,
        Cmd::BuyCancel { draft_id } => {
            serde_json::to_value(cancel_purchase_draft(home, &draft_id)?)?
        }
        Cmd::WatchAdd {
            platform,
            sku,
            title,
            target_price,
            current_price,
        } => serde_json::to_value(watch_add(
            home,
            Platform::parse(&platform)?,
            &sku,
            &title,
            &target_price,
            &current_price,
        )?)?,
        Cmd::WatchRemove { id } => {
            serde_json::json!({ "removed": watch_remove(home, &id)?, "id": id })
        }
    };
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
