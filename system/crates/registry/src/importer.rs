//! One-Click Merchant Store Importer (`baize-registry import-shop`).
//!
//! Solves small-merchant migration friction for Directory Provider ground-force deployments:
//! ingests store catalogs from Meituan, Ele.me, Taobao/Tmall (Qianniu), JD (Jingmai),
//! Douyin (Laike/Shop), or plain wall menus via 4 resilient tracks:
//!   - Track A: Merchant-authenticated `diting` session (merchant scans own backend QR once; 0 anti-bot risk)
//!   - Track B: Public store share URL via `diting` JS-rendered fetch (auto-detects login/slider walls honestly)
//!   - Track C: Exported CSV / TSV / JSON spreadsheets from platform merchant backends (CN + EN header mapping)
//!   - Track D: Plain-text menu or wall-menu photo via OpenAI-compatible multimodal LLM
//!
//! Emits a complete ready-to-serve Baize merchant bundle into `<shop_dir>` (default `/home/shop`):
//!   1. `SHOP.md` & `menu.json` (read directly by isolated `merchant_clerk` sandbox)
//!   2. `app/app.json` + `app/index.html` (auto-generated `baize.app.v1` visual ordering mini-app)
//!   3. `gateway-merchant.toml` (mandatory-TLS `agent://` merchant gateway template)
//!   4. `poster.html` (printable counter/table-tent Dual-QR poster: WeChat `/join` + Baize `agent://`)
//!   5. Optional one-click registration into Root Registry (`POST /api/v1/root/register`)

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::concierge::{html_escape, render_qr_svg};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourcePlatform {
    Meituan,
    Eleme,
    Taobao,
    Jd,
    Douyin,
    Generic,
}

impl SourcePlatform {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Meituan => "meituan",
            Self::Eleme => "eleme",
            Self::Taobao => "taobao",
            Self::Jd => "jd",
            Self::Douyin => "douyin",
            Self::Generic => "generic",
        }
    }

    pub fn display_zh(&self) -> &'static str {
        match self {
            Self::Meituan => "美团",
            Self::Eleme => "饿了么",
            Self::Taobao => "淘宝/天猫",
            Self::Jd => "京东",
            Self::Douyin => "抖音",
            Self::Generic => "自有菜单",
        }
    }

    pub fn detect(hint: Option<&str>, url_or_text: &str) -> Self {
        if let Some(h) = hint.map(|s| s.trim().to_ascii_lowercase()) {
            match h.as_str() {
                "meituan" | "mt" | "美团" => return Self::Meituan,
                "eleme" | "ele" | "饿了么" => return Self::Eleme,
                "taobao" | "tmall" | "tb" | "qianniu" | "淘宝" | "天猫" => return Self::Taobao,
                "jd" | "jingdong" | "jingmai" | "京东" => return Self::Jd,
                "douyin" | "dy" | "laike" | "抖音" | "抖店" => return Self::Douyin,
                "generic" | "local" => return Self::Generic,
                _ => {}
            }
        }
        let low = url_or_text.to_ascii_lowercase();
        if low.contains("meituan") || low.contains("dianping") || url_or_text.contains("美团") {
            Self::Meituan
        } else if low.contains("ele.me") || low.contains("eleme") || url_or_text.contains("饿了么") {
            Self::Eleme
        } else if low.contains("taobao")
            || low.contains("tmall")
            || low.contains("qianniu")
            || url_or_text.contains("淘宝")
            || url_or_text.contains("天猫")
            || url_or_text.contains("千牛")
        {
            Self::Taobao
        } else if low.contains("jd.com")
            || low.contains("3.cn")
            || low.contains("jingmai")
            || low.contains("jingdong")
            || url_or_text.contains("京东")
            || url_or_text.contains("京麦")
        {
            Self::Jd
        } else if low.contains("douyin")
            || low.contains("jinritemai")
            || low.contains("laike")
            || url_or_text.contains("抖音")
            || url_or_text.contains("抖店")
        {
            Self::Douyin
        } else {
            Self::Generic
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuItem {
    pub id: String,
    pub name: String,
    pub category: String,
    pub price_yuan: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_price_yuan: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub specs: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub stock: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub image_url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_platform: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_sku_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreProfile {
    pub title: String,
    pub tagline: String,
    pub category: String,
    pub city: String,
    pub address: String,
    pub hours: String,
    pub delivery_note: String,
    pub phone: String,
    pub source_platform: SourcePlatform,
    pub source_url: String,
    pub directory_id: String,
    pub directory_join_url: String,
    pub agent_uri: String,
    pub app_manifest_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopBundleReport {
    pub shop_dir: String,
    pub title: String,
    pub source_platform: String,
    pub item_count: usize,
    pub categories: Vec<String>,
    pub files_written: Vec<String>,
    pub registered_merchant_id: Option<String>,
}

/// Normalize a raw price string such as `"¥39.90"`, `"28元"`, `"19.5/份"` into CNY yuan.
pub fn parse_price_yuan(raw: &str) -> Option<f64> {
    let mut num = String::new();
    let mut seen_dot = false;
    for c in raw.chars() {
        if c.is_ascii_digit() {
            num.push(c);
        } else if c == '.' && !seen_dot && !num.is_empty() {
            seen_dot = true;
            num.push(c);
        } else if !num.is_empty() {
            break;
        }
    }
    let val: f64 = num.parse().ok()?;
    if (0.0..=1_000_000.0).contains(&val) {
        Some((val * 100.0).round() / 100.0)
    } else {
        None
    }
}

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if matches!(c, '-' | '_') && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "baize-shop".to_string()
    } else {
        trimmed.chars().take(32).collect()
    }
}

fn split_specs(raw: &str) -> Vec<String> {
    raw.split(|c| matches!(c, '/' | '|' | '、' | ',' | '，' | ';' | '；'))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(12)
        .map(str::to_string)
        .collect()
}

/// RFC-4180 aware CSV/TSV row parser handling quoted fields & escaped quotes.
fn parse_delimited_line(line: &str, delim: char) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' && cur.is_empty() {
            in_quotes = true;
        } else if c == delim {
            fields.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    fields.push(cur.trim().to_string());
    fields
}

/// Track C: Import exported CSV / TSV / JSON product tables from Meituan / Ele.me /
/// Taobao Qianniu / JD Jingmai / Douyin Laike merchant backends.
pub fn import_from_file(
    path: &Path,
    platform_hint: Option<&str>,
) -> Result<(Option<String>, SourcePlatform, Vec<MenuItem>)> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| anyhow!("读取导入文件 {} 失败: {e}", path.display()))?;
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        bail!("导入文件 {} 内容为空", path.display());
    }
    let platform = SourcePlatform::detect(
        platform_hint,
        &format!("{} {}", path.display(), &trimmed[..trimmed.len().min(512)]),
    );

    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "json" || trimmed.starts_with('[') || trimmed.starts_with('{') {
        let (title, items) = parse_json_catalog(trimmed, platform)?;
        return Ok((title, platform, items));
    }
    if ext == "csv" || ext == "tsv" || trimmed.lines().next().unwrap_or("").contains(',') || trimmed.lines().next().unwrap_or("").contains('\t') {
        let items = parse_csv_catalog(trimmed, platform)?;
        if !items.is_empty() {
            return Ok((None, platform, items));
        }
    }
    // Fallback to Track D plain-text menu parser
    let items = import_from_text(trimmed, platform)?;
    Ok((None, platform, items))
}

fn parse_json_catalog(raw: &str, platform: SourcePlatform) -> Result<(Option<String>, Vec<MenuItem>)> {
    let v: Value = serde_json::from_str(raw).map_err(|e| anyhow!("JSON 解析失败: {e}"))?;
    let store_title = v
        .get("title")
        .or_else(|| v.get("shopName"))
        .or_else(|| v.get("store_name"))
        .or_else(|| v.get("store").and_then(|s| s.get("title").or_else(|| s.get("name"))))
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut arr: Vec<Value> = Vec::new();
    if let Some(a) = v.as_array() {
        arr = a.clone();
    } else if let Some(tags) = v.get("food_spu_tags").and_then(|x| x.as_array()) {
        // Meituan Waimai merchant/H5 nested category structure: food_spu_tags[].spus[]
        for tag in tags {
            let cat = tag.get("name").and_then(|x| x.as_str()).unwrap_or("热销推荐");
            if let Some(spus) = tag.get("spus").and_then(|x| x.as_array()) {
                for spu in spus {
                    let mut cloned = spu.clone();
                    if let Some(obj) = cloned.as_object_mut() {
                        obj.entry("category").or_insert_with(|| json!(cat));
                        let extracted = obj.get("skus").and_then(|x| x.as_array()).and_then(|skus| {
                            if skus.is_empty() {
                                return None;
                            }
                            let specs: Vec<String> = skus
                                .iter()
                                .filter_map(|s| s.get("spec").and_then(|x| x.as_str()).map(str::trim))
                                .filter(|s| !s.is_empty())
                                .map(str::to_string)
                                .collect();
                            let first_price = skus[0].get("price").cloned();
                            Some((specs, first_price))
                        });
                        if let Some((specs, first_price)) = extracted {
                            if !specs.is_empty() {
                                obj.entry("specs").or_insert_with(|| json!(specs));
                            }
                            if obj.get("min_price").is_none()
                                && obj.get("price").is_none()
                                && let Some(p) = first_price
                            {
                                obj.insert("price".into(), p);
                            }
                        }
                    }
                    arr.push(cloned);
                }
            }
        }
    } else if let Some(menus) = v.get("menu").and_then(|x| x.as_array())
        && menus.iter().any(|m| m.get("foods").and_then(|f| f.as_array()).is_some())
    {
        // Ele.me nested category structure: menu[].foods[].specfoods[]
        for cat_obj in menus {
            let cat = cat_obj.get("name").and_then(|x| x.as_str()).unwrap_or("热销推荐");
            if let Some(foods) = cat_obj.get("foods").and_then(|x| x.as_array()) {
                for food in foods {
                    let mut cloned = food.clone();
                    if let Some(obj) = cloned.as_object_mut() {
                        obj.entry("category").or_insert_with(|| json!(cat));
                        let extracted = obj.get("specfoods").and_then(|x| x.as_array()).and_then(|sfs| {
                            if sfs.is_empty() {
                                return None;
                            }
                            let specs: Vec<String> = sfs
                                .iter()
                                .filter_map(|s| s.get("specs_name").or_else(|| s.get("name")).and_then(|x| x.as_str()))
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(str::to_string)
                                .collect();
                            let first_price = sfs[0].get("price").cloned();
                            Some((specs, first_price))
                        });
                        if let Some((specs, first_price)) = extracted {
                            if specs.len() >= 2 {
                                obj.entry("specs").or_insert_with(|| json!(specs));
                            }
                            if obj.get("price").is_none()
                                && let Some(p) = first_price
                            {
                                obj.insert("price".into(), p);
                            }
                        }
                    }
                    arr.push(cloned);
                }
            }
        }
    } else {
        for key in [
            "items",
            "menu",
            "products",
            "product_list",
            "groupon_list",
            "goods",
            "wareList",
            "auctionList",
            "itemList",
            "skus",
            "list",
            "data",
            "spus",
        ] {
            if let Some(a) = v.get(key).and_then(|x| x.as_array()) {
                arr = a.clone();
                break;
            }
        }
    }
    if arr.is_empty() {
        bail!("JSON 中未找到商品数组（支持数组根、美团 food_spu_tags、饿了么 menu.foods、淘宝 auctionList、京东 wareList、抖音 product_list 等）");
    }

    let mut out = Vec::new();
    for (idx, item) in arr.iter().enumerate() {
        if let Some(m) = value_to_menu_item(item, idx + 1, platform) {
            out.push(m);
        }
    }
    if out.is_empty() {
        bail!("未能从 JSON 数组中解析出有效商品条目（每条至少需要名称与价格）");
    }
    Ok((store_title, out))
}

fn pick_str<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for k in keys {
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t);
            }
        }
    }
    None
}

fn pick_price(v: &Value, keys: &[&str]) -> Option<f64> {
    for k in keys {
        if let Some(val) = v.get(*k) {
            if let Some(f) = val.as_f64()
                && (0.0..=1_000_000.0).contains(&f)
            {
                return Some((f * 100.0).round() / 100.0);
            }
            if let Some(s) = val.as_str()
                && let Some(f) = parse_price_yuan(s)
            {
                return Some(f);
            }
        }
    }
    None
}

fn value_to_menu_item(v: &Value, seq: usize, platform: SourcePlatform) -> Option<MenuItem> {
    let name = pick_str(
        v,
        &[
            "name",
            "title",
            "spuName",
            "skuName",
            "goodsName",
            "itemName",
            "wareName",
            "auctionTitle",
            "product_name",
            "商品名称",
            "菜品名称",
            "名称",
            "标题",
        ],
    )?
    .chars()
    .take(80)
    .collect::<String>();

    let price_yuan = pick_price(
        v,
        &[
            "price_yuan",
            "priceYuan",
            "price",
            "min_price",
            "minPrice",
            "jdPrice",
            "salePrice",
            "currentPrice",
            "售价",
            "现价",
            "价格",
            "单价",
        ],
    )
    .or_else(|| {
        // Douyin Laike / Taobao API integer cents (分 -> 元)
        pick_price(v, &["sale_price_fen", "price_fen", "actual_amount_fen", "origin_price_fen"])
            .map(|fen| (fen / 100.0 * 100.0).round() / 100.0)
    })?;

    let original_price_yuan = pick_price(
        v,
        &["original_price_yuan", "originalPrice", "originPrice", "marketPrice", "原价", "划线价"],
    );
    let category = pick_str(v, &["category", "categoryName", "tagName", "分类", "品类", "类目"])
        .unwrap_or("热销推荐")
        .to_string();
    let description = pick_str(v, &["description", "desc", "summary", "卖点", "描述", "简介"])
        .unwrap_or("")
        .chars()
        .take(200)
        .collect();
    let image_url = pick_str(v, &["image_url", "imageUrl", "image", "pic", "picture", "主图", "图片"])
        .unwrap_or("")
        .to_string();
    let source_sku_id = pick_str(v, &["source_sku_id", "skuId", "spuId", "id", "商品ID", "编码"])
        .map(str::to_string)
        .or_else(|| v.get("id").and_then(|x| x.as_i64()).map(|n| n.to_string()))
        .unwrap_or_default();
    let specs: Vec<String> = if let Some(arr) = v.get("specs").and_then(|x| x.as_array()) {
        arr.iter()
            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect()
    } else if let Some(s) = pick_str(v, &["specs", "spec", "规格", "属性", "口味"]) {
        split_specs(s)
    } else {
        Vec::new()
    };
    let stock = v
        .get("stock")
        .or_else(|| v.get("库存"))
        .and_then(|x| {
            x.as_u64()
                .or_else(|| x.as_str().and_then(|s| s.trim().parse().ok()))
        })
        .unwrap_or(99)
        .min(999_999) as u32;

    Some(MenuItem {
        id: format!("sku_{seq:03}"),
        name,
        category,
        price_yuan,
        original_price_yuan,
        specs,
        description,
        stock,
        image_url,
        source_platform: platform.as_str().to_string(),
        source_sku_id,
    })
}

fn parse_csv_catalog(raw: &str, platform: SourcePlatform) -> Result<Vec<MenuItem>> {
    let mut lines = raw.lines().filter(|l| !l.trim().is_empty());
    let Some(header_line) = lines.next() else {
        return Ok(Vec::new());
    };
    let delim = if header_line.matches('\t').count() > header_line.matches(',').count() {
        '\t'
    } else {
        ','
    };
    let headers: Vec<String> = parse_delimited_line(header_line, delim)
        .into_iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();

    let find_col = |candidates: &[&str]| -> Option<usize> {
        headers.iter().position(|h| {
            candidates
                .iter()
                .any(|c| h == c || h.contains(c))
        })
    };

    let c_name = find_col(&["商品名称", "菜品名称", "菜名", "品名", "标题", "名称", "name", "title"]);
    let c_price = find_col(&["售价", "现价", "单价", "价格", "price_yuan", "price"]);
    let (Some(i_name), Some(i_price)) = (c_name, c_price) else {
        return Ok(Vec::new());
    };
    let c_cat = find_col(&["分类", "品类", "类目", "分组", "category"]);
    let c_orig = find_col(&["原价", "划线价", "original_price"]);
    let c_spec = find_col(&["规格", "口味", "属性", "specs", "spec"]);
    let c_desc = find_col(&["描述", "简介", "卖点", "备注", "description", "desc"]);
    let c_stock = find_col(&["库存", "stock", "qty"]);
    let c_img = find_col(&["主图", "图片", "image", "pic"]);
    let c_sku = find_col(&["商品id", "编码", "sku", "id"]);

    let mut out = Vec::new();
    for line in lines {
        let cols = parse_delimited_line(line, delim);
        let name = cols.get(i_name).map(|s| s.trim()).unwrap_or("");
        let price_raw = cols.get(i_price).map(|s| s.trim()).unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let Some(price_yuan) = parse_price_yuan(price_raw) else {
            continue;
        };
        let category = c_cat
            .and_then(|i| cols.get(i))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("热销推荐")
            .to_string();
        let original_price_yuan = c_orig
            .and_then(|i| cols.get(i))
            .and_then(|s| parse_price_yuan(s));
        let specs = c_spec
            .and_then(|i| cols.get(i))
            .map(|s| split_specs(s))
            .unwrap_or_default();
        let description = c_desc
            .and_then(|i| cols.get(i))
            .map(|s| s.trim().chars().take(200).collect())
            .unwrap_or_default();
        let stock = c_stock
            .and_then(|i| cols.get(i))
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(99);
        let image_url = c_img
            .and_then(|i| cols.get(i))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let source_sku_id = c_sku
            .and_then(|i| cols.get(i))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        let seq = out.len() + 1;
        out.push(MenuItem {
            id: format!("sku_{seq:03}"),
            name: name.chars().take(80).collect(),
            category,
            price_yuan,
            original_price_yuan,
            specs,
            description,
            stock,
            image_url,
            source_platform: platform.as_str().to_string(),
            source_sku_id,
        });
    }
    Ok(out)
}

/// Track D (text): Parse pasted plain-text menus / price lists into canonical `MenuItem`s.
/// Supports category headers (`【面食】`, `# 饮品`) and lines like `红烧牛肉面 26` / `黄焖鸡（微辣/不辣） ¥22.5`.
pub fn import_from_text(raw: &str, platform: SourcePlatform) -> Result<Vec<MenuItem>> {
    let mut out = Vec::new();
    let mut current_cat = "招牌推荐".to_string();

    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        // Category header detection
        if t.starts_with('#') {
            let cat = t.trim_start_matches('#').trim();
            if !cat.is_empty() {
                current_cat = cat.chars().take(24).collect();
            }
            continue;
        }
        if (t.starts_with('【') && t.ends_with('】')) || (t.starts_with('[') && t.ends_with(']')) {
            let cat = t.trim_matches(|c| matches!(c, '【' | '】' | '[' | ']')).trim();
            if !cat.is_empty() {
                current_cat = cat.chars().take(24).collect();
            }
            continue;
        }

        // Look for trailing price token (e.g. "¥26.5", "￥18", "22元", or standalone trailing number)
        let tokens: Vec<&str> = t.split_whitespace().collect();
        let mut parsed_price = None;
        let mut name_part = String::new();

        if tokens.len() >= 2 {
            let last = tokens[tokens.len() - 1];
            if let Some(p) = parse_price_yuan(last)
                && (last.contains('¥')
                    || last.contains('￥')
                    || last.contains('元')
                    || last.chars().all(|c| c.is_ascii_digit() || c == '.'))
            {
                parsed_price = Some(p);
                name_part = tokens[..tokens.len() - 1].join(" ");
            }
        }
        if parsed_price.is_none()
            && let Some(pos) = t.rfind(['¥', '￥'])
        {
            let right = &t[pos..];
            if let Some(p) = parse_price_yuan(right) {
                parsed_price = Some(p);
                name_part = t[..pos].trim().to_string();
            }
        }

        let Some(price_yuan) = parsed_price else {
            continue;
        };
        let cleaned = name_part
            .trim_start_matches(|c: char| matches!(c, '-' | '*' | '•' | '·') || c.is_ascii_digit() || c == '.')
            .trim();
        if cleaned.is_empty() {
            continue;
        }

        // Optional inline specs in parentheses: `招牌黄焖鸡（微辣/中辣）`
        let mut specs = Vec::new();
        let mut final_name = cleaned.to_string();
        if let (Some(l), Some(r)) = (cleaned.find(['（', '(']), cleaned.rfind(['）', ')']))
            && r > l
        {
            let inside = &cleaned[l + cleaned[l..].chars().next().unwrap().len_utf8()..r];
            let sp = split_specs(inside);
            if sp.len() >= 2 {
                specs = sp;
                final_name = format!("{}{}", cleaned[..l].trim(), cleaned[r + cleaned[r..].chars().next().unwrap().len_utf8()..].trim())
                    .trim()
                    .to_string();
            }
        }

        let seq = out.len() + 1;
        out.push(MenuItem {
            id: format!("sku_{seq:03}"),
            name: final_name.chars().take(80).collect(),
            category: current_cat.clone(),
            price_yuan,
            original_price_yuan: None,
            specs,
            description: String::new(),
            stock: 99,
            image_url: String::new(),
            source_platform: platform.as_str().to_string(),
            source_sku_id: String::new(),
        });
    }

    if out.is_empty() {
        bail!("未能从文本中识别出「菜品/商品名 + 价格」行，请检查格式或改用 CSV/JSON 导入");
    }
    Ok(out)
}

/// Track A & B: Import from Meituan / Ele.me / Taobao / JD / Douyin via local `diting` engine.
/// - With `session_id` (Track A): reads directly from the merchant's own authenticated backend
///   session inside `diting` via `/api/v1/session/<id>/eval` (zero anti-bot friction).
/// - Without `session_id` (Track B): fetches public store link via `/api/v1/fetch` and honestly
///   reports if a login wall or security slider blocks anonymous scraping.
pub async fn import_from_diting(
    diting_base: &str,
    url: Option<&str>,
    session_id: Option<&str>,
    platform_hint: Option<&str>,
) -> Result<(Option<String>, SourcePlatform, Vec<MenuItem>)> {
    let base = diting_base.trim_end_matches('/');
    let platform = SourcePlatform::detect(platform_hint, url.unwrap_or(""));
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(30))
        .build()?;

    let mut page_title: Option<String> = None;
    let mut raw_text = String::new();
    let mut extracted_items: Vec<MenuItem> = Vec::new();

    if let Some(sid) = session_id.map(str::trim).filter(|s| !s.is_empty()) {
        // Track A: authenticated merchant backend session inside diting
        if let Some(u) = url.map(str::trim).filter(|s| !s.is_empty()) {
            let nav_url = format!("{base}/api/v1/session/{}/navigate", urlencoding::encode(sid));
            let _ = client.post(&nav_url).json(&json!({ "url": u })).send().await;
        }
        let js = r#"(() => {
  const out = { title: document.title || '', items: [], text: (document.body && document.body.innerText) ? document.body.innerText.slice(0, 40000) : '' };
  const seen = new Set();
  // 1. JSON-LD Product / MenuItem
  for (const s of document.querySelectorAll('script[type="application/ld+json"]')) {
    try {
      const d = JSON.parse(s.textContent || '{}');
      const arr = Array.isArray(d) ? d : (d.itemListElement || [d]);
      for (const it of arr) {
        const name = it && (it.name || (it.item && it.item.name));
        const price = it && ((it.offers && it.offers.price) || it.price);
        if (name && price != null && !seen.has(name)) {
          seen.add(name);
          out.items.push({ name: String(name), price: Number(price), description: String(it.description || ''), image: String(it.image || '') });
        }
      }
    } catch (_) {}
  }
  // 2. Generic merchant backend / storefront DOM cards containing price markers
  const nodes = document.querySelectorAll('[class*="food"],[class*="dish"],[class*="item"],[class*="goods"],[class*="product"],[class*="sku"],tr');
  for (const el of nodes) {
    if (out.items.length >= 300) break;
    const txt = (el.innerText || '').trim();
    if (!txt || txt.length > 260) continue;
    const m = txt.match(/(?:¥|￥)\s*(\d+(?:\.\d{1,2})?)/);
    if (!m) continue;
    const lines = txt.split(/\n+/).map(x => x.trim()).filter(Boolean);
    const name = lines.find(l => !l.startsWith('¥') && !l.startsWith('￥') && l.length >= 2 && l.length <= 60);
    if (!name || seen.has(name)) continue;
    seen.add(name);
    const img = el.querySelector('img');
    out.items.push({ name, price: parseFloat(m[1]), image: img ? (img.src || '') : '' });
  }
  return JSON.stringify(out);
})()"#;
        let eval_url = format!("{base}/api/v1/session/{}/eval", urlencoding::encode(sid));
        let resp = client
            .post(&eval_url)
            .json(&json!({ "script": js }))
            .send()
            .await
            .map_err(|e| anyhow!("连接本地 diting ({base}) 失败: {e}"))?;
        if !resp.status().is_success() {
            bail!("diting session eval 返回 HTTP {}", resp.status());
        }
        let v: Value = resp.json().await?;
        let payload_str = v
            .get("result")
            .or_else(|| v.get("value"))
            .and_then(|x| x.as_str())
            .unwrap_or("");
        if let Ok(parsed) = serde_json::from_str::<Value>(payload_str) {
            page_title = parsed
                .get("title")
                .and_then(|x| x.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            raw_text = parsed
                .get("text")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            if let Some(arr) = parsed.get("items").and_then(|x| x.as_array()) {
                for (i, it) in arr.iter().enumerate() {
                    if let Some(m) = value_to_menu_item(it, i + 1, platform) {
                        extracted_items.push(m);
                    }
                }
            }
        }
    } else {
        // Track B: public store share link via diting /api/v1/fetch
        let target_url = url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("使用 --from-diting 时须提供店铺链接（或 --session）"))?;
        let fetch_url = format!("{base}/api/v1/fetch");
        let resp = client
            .post(&fetch_url)
            .json(&json!({ "url": target_url, "format": "markdown" }))
            .send()
            .await
            .map_err(|e| anyhow!("连接本地 diting ({base}) 失败: {e}"))?;
        if !resp.status().is_success() {
            bail!("diting fetch 返回 HTTP {}", resp.status());
        }
        let v: Value = resp.json().await?;
        page_title = v
            .get("title")
            .and_then(|x| x.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        raw_text = v
            .get("markdown")
            .or_else(|| v.get("content"))
            .or_else(|| v.get("text"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        if let Some(arr) = v.get("items").and_then(|x| x.as_array()) {
            for (i, it) in arr.iter().enumerate() {
                if let Some(m) = value_to_menu_item(it, i + 1, platform) {
                    extracted_items.push(m);
                }
            }
        }
    }

    if extracted_items.is_empty() && !raw_text.trim().is_empty() {
        if let Ok(text_items) = import_from_text(&raw_text, platform) {
            extracted_items = text_items;
        }
    }

    if extracted_items.is_empty() {
        let low = raw_text.to_ascii_lowercase();
        let blocked_wall = raw_text.contains("滑块")
            || raw_text.contains("安全验证")
            || raw_text.contains("请登录")
            || raw_text.contains("访问被拒绝")
            || low.contains("captcha")
            || low.contains("verify");
        if blocked_wall {
            bail!(
                "目标{}页面触发登录墙/安全验证（白泽严禁绕过验证码）。请选用更稳的两种方式：\n\
                 1) 商家在本地 diting 窗口扫码登录自家商家后台后传 --session <id>（0 风控全量导入）；\n\
                 2) 在商家后台导出商品 CSV/JSON 表，运行 baize-registry import-shop --from-file <表格>",
                platform.display_zh()
            );
        }
        bail!(
            "已抓取{}页面但未识别到商品条目，建议改用商家后台导出表（--from-file）或菜单拍照（--from-menu-photo）",
            platform.display_zh()
        );
    }

    Ok((page_title, platform, extracted_items))
}

/// Track D (vision): Parse a printed wall-menu photo via OpenAI-compatible multimodal LLM.
pub async fn import_from_menu_photo(
    image_path: &Path,
    llm_base: &str,
    llm_key: &str,
    llm_model: &str,
) -> Result<(Option<String>, Vec<MenuItem>)> {
    let bytes = std::fs::read(image_path)
        .map_err(|e| anyhow!("读取菜单图片 {} 失败: {e}", image_path.display()))?;
    if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
        bail!("菜单图片大小需在 1B..8MB 之间");
    }
    let mime = match image_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("jpg")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "image/jpeg",
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let data_url = format!("data:{mime};base64,{b64}");

    let endpoint = format!(
        "{}/chat/completions",
        llm_base.trim_end_matches('/')
    );
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()?;
    let body = json!({
        "model": llm_model,
        "temperature": 0.1,
        "messages": [
            {
                "role": "system",
                "content": "你是商号菜单结构化提取器。只输出合法 JSON（不要 markdown 代码块），格式：{\"title\":\"店名\",\"items\":[{\"name\":\"菜名\",\"category\":\"分类\",\"price_yuan\":22.0,\"specs\":[\"微辣\",\"中辣\"],\"description\":\"\"}]}"
            },
            {
                "role": "user",
                "content": [
                    { "type": "text", "text": "请识别图中菜单的所有菜品名称、分类、规格与价格，输出 JSON。" },
                    { "type": "image_url", "image_url": { "url": data_url } }
                ]
            }
        ]
    });
    let resp = client
        .post(&endpoint)
        .bearer_auth(llm_key)
        .json(&body)
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!("多模态菜单识别 HTTP {}", resp.status());
    }
    let v: Value = resp.json().await?;
    let content = v
        .pointer("/choices/0/message/content")
        .and_then(|x| x.as_str())
        .ok_or_else(|| anyhow!("模型未返回内容"))?;
    let stripped = content
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    parse_json_catalog(stripped, SourcePlatform::Generic)
}

/// Incremental merge helper: updates existing SKUs by `(source_sku_id | name)` and appends new ones,
/// avoiding duplicates when re-importing refreshed catalogs from merchant backends.
pub fn merge_menu_items(existing: Vec<MenuItem>, incoming: Vec<MenuItem>) -> Vec<MenuItem> {
    let mut out = existing;
    for mut item in incoming {
        let matched = out.iter_mut().find(|e| {
            (!item.source_sku_id.is_empty() && e.source_sku_id == item.source_sku_id)
                || e.name.eq_ignore_ascii_case(&item.name)
        });
        if let Some(ex) = matched {
            ex.price_yuan = item.price_yuan;
            if item.original_price_yuan.is_some() {
                ex.original_price_yuan = item.original_price_yuan;
            }
            if !item.specs.is_empty() {
                ex.specs = item.specs;
            }
            if !item.description.is_empty() {
                ex.description = item.description;
            }
            if !item.image_url.is_empty() {
                ex.image_url = item.image_url;
            }
            ex.stock = item.stock;
        } else {
            item.id = format!("sku_{:03}", out.len() + 1);
            out.push(item);
        }
    }
    out
}

/// Write the complete ready-to-serve Baize merchant storefront bundle into `shop_dir`:
/// `SHOP.md`, `menu.json`, `app/app.json`, `app/index.html`, `gateway-merchant.toml`, `manifest.json`, `poster.html`.
pub fn write_shop_bundle(
    shop_dir: &Path,
    profile: &StoreProfile,
    items: &[MenuItem],
) -> Result<ShopBundleReport> {
    write_shop_bundle_with_options(shop_dir, profile, items, false, false)
}

pub fn write_shop_bundle_with_options(
    shop_dir: &Path,
    profile: &StoreProfile,
    items: &[MenuItem],
    merge_existing: bool,
    auto_ipv6: bool,
) -> Result<ShopBundleReport> {
    if profile.title.trim().is_empty() {
        bail!("商号名称 title 不能为空");
    }
    if items.is_empty() {
        bail!("导入商品列表不能为空");
    }
    std::fs::create_dir_all(shop_dir.join("app"))?;
    let mut files_written = Vec::new();

    let final_items: Vec<MenuItem> = if merge_existing {
        let existing: Vec<MenuItem> = std::fs::read_to_string(shop_dir.join("menu.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        merge_menu_items(existing, items.to_vec())
    } else {
        items.to_vec()
    };
    let items = final_items.as_slice();

    // 1. menu.json (consumed directly by merchant_clerk shop_read_menu)
    let menu_path = shop_dir.join("menu.json");
    write_atomic(&menu_path, &serde_json::to_string_pretty(items)?)?;
    files_written.push(menu_path.display().to_string());

    // Collect distinct categories in insertion order
    let mut categories: Vec<String> = Vec::new();
    for it in items {
        if !categories.contains(&it.category) {
            categories.push(it.category.clone());
        }
    }

    // 2. SHOP.md (consumed directly by merchant_clerk system prompt)
    let mut shop_md = format!(
        "# {}\n\n\
         - **简介**：{}\n\
         - **品类**：{}\n\
         - **城市**：{}\n\
         - **地址**：{}\n\
         - **营业时间**：{}\n\
         - **配送/取餐**：{}\n\
         - **来源搬店**：{}（共 {} 件商品，零平台抽成直连）\n",
        profile.title,
        if profile.tagline.is_empty() {
            "白泽直连商号 · 现做现发 · 零平台抽成"
        } else {
            &profile.tagline
        },
        profile.category,
        profile.city,
        if profile.address.is_empty() { "见门店导航" } else { &profile.address },
        if profile.hours.is_empty() { "09:00-22:00" } else { &profile.hours },
        if profile.delivery_note.is_empty() {
            "到店自取 / 周边配送（下单前与顾客确认）"
        } else {
            &profile.delivery_note
        },
        profile.source_platform.display_zh(),
        items.len()
    );
    if !profile.phone.is_empty() {
        shop_md.push_str(&format!("- **联系电话**：{}\n", profile.phone));
    }
    shop_md.push_str(&format!("- **商品分类**：{}\n", categories.join(" / ")));
    let shop_md_path = shop_dir.join("SHOP.md");
    write_atomic(&shop_md_path, &shop_md)?;
    files_written.push(shop_md_path.display().to_string());

    // 3. Auto-generated `baize.app.v1` companion visual ordering mini-app
    let app_id = format!("shop-{}", sanitize_slug(&profile.title));
    let app_json = json!({
        "spec": "baize.app.v1",
        "id": app_id,
        "name": profile.title,
        "version": "0.1.0",
        "kind": "web",
        "entry": "index.html",
        "description": format!("{} 商号点单小程序（一键搬店自动生成 · 共 {} 件商品）", profile.title, items.len()),
    });
    let app_json_path = shop_dir.join("app/app.json");
    write_atomic(&app_json_path, &serde_json::to_string_pretty(&app_json)?)?;
    files_written.push(app_json_path.display().to_string());

    let app_html = render_storefront_app_html(profile, items, &categories);
    let app_html_path = shop_dir.join("app/index.html");
    write_atomic(&app_html_path, &app_html)?;
    files_written.push(app_html_path.display().to_string());

    // 4. Ready-to-use aginx-gateway merchant template (mandatory TLS agent:// + native uds_agent merchant_clerk, fixes P0-4!)
    let rec_dirs_toml = if profile.directory_id.trim().is_empty() {
        "[]".to_string()
    } else {
        format!("[\"{}\"]", profile.directory_id.trim().replace('"', ""))
    };
    let app_manifest_toml = profile
        .app_manifest_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|u| format!("app_manifest_url = \"{}\"\n", u.replace('"', "")))
        .unwrap_or_default();
    let gw_toml = format!(
        "# Auto-generated by `baize-registry import-shop` for 「{}」\n\
         # 强制安全边界：access=private + auto_approve_agents=[\"merchant_clerk\"] + native uds_agent（零店主隐私泄露）\n\
         [server]\n\
         mode = \"direct\"\n\
         host = \"0.0.0.0\"\n\
         port = 8443\n\
         access = \"private\"\n\
         auto_approve = true\n\
         auto_approve_agents = [\"merchant_clerk\"]\n\
         recommended_directories = {rec_dirs_toml}\n\
         tls_cert = \"/etc/aginx/tls/server.crt\"\n\
         tls_key = \"/etc/aginx/tls/server.key\"\n\n\
         [agents]\n\
         default = \"merchant_clerk\"\n\n\
         [[agents.list]]\n\
         id = \"merchant_clerk\"\n\
         name = \"{} · 白泽店小二\"\n\
         uds_agent = \"merchant_clerk\"\n\
         enabled = true\n\n\
         [agents.list.card]\n\
         kind = \"merchant\"\n\
         title = \"{}\"\n\
         tagline = \"{}\"\n\
         public_auto_approve = true\n\
         {app_manifest_toml}",
        profile.title.replace('"', ""),
        profile.title.replace('"', ""),
        profile.title.replace('"', ""),
        if profile.tagline.is_empty() {
            "白泽直连商号 · 零抽成现做现送".to_string()
        } else {
            profile.tagline.replace('"', "")
        },
    );
    let gw_path = shop_dir.join("gateway-merchant.toml");
    write_atomic(&gw_path, &gw_toml)?;
    files_written.push(gw_path.display().to_string());

    // 4b. Self-certifying P2P MerchantManifest + Ed25519 merchant_key.json (0600)
    if !profile.agent_uri.trim().is_empty()
        && baize_acp::AgentUrl::parse(&profile.agent_uri).is_ok()
    {
        let key_path = shop_dir.join("merchant_key.json");
        let (m_priv, m_pub) = if key_path.exists() {
            let v: Value =
                serde_json::from_str(&std::fs::read_to_string(&key_path).unwrap_or_default())
                    .unwrap_or_default();
            (
                v["privateKeyHex"].as_str().unwrap_or("").to_string(),
                v["publicKeyHex"].as_str().unwrap_or("").to_string(),
            )
        } else {
            let (sk, pk) = baize_acp::generate_ed25519_keypair();
            write_atomic(
                &key_path,
                &serde_json::to_string_pretty(&json!({
                    "privateKeyHex": sk,
                    "publicKeyHex": pk,
                }))?,
            )?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
            }
            (sk, pk)
        };
        if m_priv.len() == 64 {
            let now = chrono::Utc::now().timestamp();
            let mut endpoints = Vec::new();
            if auto_ipv6 {
                let agent_seg = baize_acp::AgentUrl::parse(&profile.agent_uri)
                    .ok()
                    .and_then(|u| u.agent)
                    .unwrap_or_else(|| "merchant_clerk".to_string());
                for v6 in baize_acp::detect_local_global_ipv6_addrs() {
                    endpoints.push(format!("agent://[{v6}]:8443/{agent_seg}"));
                }
            }
            endpoints.push(profile.agent_uri.clone());
            let mut manifest = baize_acp::MerchantManifest {
                version: 1,
                merchant_id: String::new(),
                merchant_pubkey: m_pub,
                agent_uri: profile.agent_uri.clone(),
                endpoints,
                title: profile.title.clone(),
                tagline: profile.tagline.clone(),
                category: profile.category.clone(),
                city: profile.city.clone(),
                seq: 1,
                issued_at: now,
                expires_at: now + 90 * 86_400,
                merchant_sig: String::new(),
            };
            if baize_acp::sign_merchant_manifest(&m_priv, &mut manifest).is_ok() {
                let mp = shop_dir.join("manifest.json");
                write_atomic(&mp, &serde_json::to_string_pretty(&manifest)?)?;
                files_written.push(mp.display().to_string());
            }
        }
    }

    // 5. Printable Counter / Table-Tent Dual-QR Poster (WeChat Directory /join + Baize agent://)
    let poster_html = render_dual_qr_poster_html(profile, items.len());
    let poster_path = shop_dir.join("poster.html");
    write_atomic(&poster_path, &poster_html)?;
    files_written.push(poster_path.display().to_string());

    Ok(ShopBundleReport {
        shop_dir: shop_dir.display().to_string(),
        title: profile.title.clone(),
        source_platform: profile.source_platform.as_str().to_string(),
        item_count: items.len(),
        categories,
        files_written,
        registered_merchant_id: None,
    })
}

/// Optional one-click registration into Baize Root Registry (auto-pushes to healthy directories).
pub async fn register_shop_with_root(
    root_url: &str,
    profile: &StoreProfile,
    shop_dir: &Path,
) -> Result<String> {
    if profile.agent_uri.trim().is_empty() {
        bail!("注册根注册局必须提供 --agent-uri（如 agent://shop.example.com:8443/merchant_clerk）");
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()?;
    let url = format!("{}/api/v1/root/register", root_url.trim_end_matches('/'));
    let mut body = json!({
        "agentUri": profile.agent_uri,
        "title": profile.title,
        "tagline": profile.tagline,
        "category": profile.category,
        "city": profile.city,
    });
    if let Some(ref amu) = profile.app_manifest_url {
        body["appManifestUrl"] = json!(amu);
    }
    let resp = client.post(&url).json(&body).send().await?;
    let status = resp.status();
    let v: Value = resp.json().await?;
    if !status.is_success() || v.get("ok") != Some(&Value::Bool(true)) {
        bail!("根注册局注册失败 HTTP {status}: {v}");
    }
    let mid = v
        .pointer("/attestation/merchantId")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if let Some(att) = v.get("attestation") {
        write_atomic(
            &shop_dir.join("attestation.json"),
            &serde_json::to_string_pretty(att)?,
        )?;
    }
    if let Some(tok) = v.get("merchantToken").and_then(|x| x.as_str()) {
        let p = shop_dir.join("merchant_token");
        write_atomic(&p, tok)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
        }
    }
    Ok(mid)
}

fn render_storefront_app_html(
    profile: &StoreProfile,
    items: &[MenuItem],
    categories: &[String],
) -> String {
    let title_esc = html_escape(&profile.title);
    let tagline_esc = html_escape(if profile.tagline.is_empty() {
        "白泽直连商号 · 零平台抽成"
    } else {
        &profile.tagline
    });
    // Safely embed JSON data avoiding `</script>` injection
    let items_json = serde_json::to_string(items)
        .unwrap_or_else(|_| "[]".into())
        .replace("</", "<\\/");
    let cats_json = serde_json::to_string(categories)
        .unwrap_or_else(|_| "[]".into())
        .replace("</", "<\\/");
    let title_js = serde_json::to_string(&profile.title)
        .unwrap_or_else(|_| "\"商号\"".into())
        .replace("</", "<\\/");

    format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no" />
<title>{title_esc} · 商号点单</title>
<style>
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{ background: #f5f5f7; color: #191919; font-family: -apple-system, BlinkMacSystemFont, "PingFang SC", sans-serif; padding-bottom: 130px; }}
  .top {{ background: #fff; padding: 28px 28px 18px; border-bottom: 1px solid #e5e5ea; }}
  .row {{ display: flex; align-items: center; justify-content: space-between; gap: 12px; }}
  .title {{ font-size: 34px; font-weight: 700; }}
  .pill {{ background: #ecfdf5; color: #047857; font-size: 20px; font-weight: 600; padding: 6px 14px; border-radius: 999px; white-space: nowrap; }}
  .sub {{ margin-top: 8px; font-size: 22px; color: #666; }}
  .search {{ margin-top: 14px; width: 100%; padding: 14px 18px; border-radius: 14px; border: 1px solid #ddd; font-size: 24px; background: #f9f9fb; }}
  .cats {{ display: flex; gap: 10px; overflow-x: auto; padding: 14px 24px 6px; }}
  .cat {{ padding: 10px 18px; border-radius: 999px; background: #fff; border: 1px solid #e5e5ea; font-size: 22px; white-space: nowrap; cursor: pointer; }}
  .cat.on {{ background: #191919; color: #fff; border-color: #191919; }}
  .grid {{ padding: 10px 24px; display: flex; flex-direction: column; gap: 16px; }}
  .card {{ background: #fff; border-radius: 20px; padding: 22px 24px; display: flex; align-items: center; justify-content: space-between; gap: 16px; border: 1px solid #ebebef; }}
  .cname {{ font-size: 28px; font-weight: 600; }}
  .cdesc {{ font-size: 20px; color: #76767a; margin-top: 6px; }}
  .cprice {{ font-size: 28px; font-weight: 700; color: #d97706; margin-top: 8px; }}
  .ctrl {{ display: flex; align-items: center; gap: 12px; }}
  .qbtn {{ width: 48px; height: 48px; border-radius: 999px; border: 1px solid #d1d5db; background: #fff; font-size: 28px; font-weight: 700; cursor: pointer; }}
  .qbtn.add {{ background: #07c160; color: #fff; border-color: #07c160; }}
  .qnum {{ font-size: 26px; font-weight: 700; min-width: 28px; text-align: center; }}
  .foot {{ position: fixed; left: 0; right: 0; bottom: 0; background: #fff; border-top: 1px solid #e5e5ea; padding: 18px 26px; display: flex; align-items: center; justify-content: space-between; }}
  .total {{ font-size: 30px; font-weight: 700; color: #191919; }}
  .fhint {{ font-size: 20px; color: #666; margin-top: 2px; }}
  .fbtn {{ background: #07c160; color: #fff; font-size: 26px; font-weight: 600; padding: 16px 30px; border-radius: 16px; border: none; cursor: pointer; }}
  .fbtn:disabled {{ background: #cbd5e1; }}
</style>
</head>
<body>
  <div class="top">
    <div class="row">
      <div class="title">{title_esc}</div>
      <div class="pill">零抽成直连</div>
    </div>
    <div class="sub">{tagline_esc}</div>
    <input class="search" id="q" placeholder="搜索菜品或商品..." />
  </div>
  <div class="cats" id="cats"></div>
  <div class="grid" id="list"></div>
  <div class="foot">
    <div>
      <div class="total" id="total">¥0.00</div>
      <div class="fhint" id="status">选好后提交建木商号，弹原生确认卡由你拍板</div>
    </div>
    <button class="fbtn" id="submitBtn" disabled>提交备单</button>
  </div>
<script>
(function () {{
  var SHOP = {title_js};
  var ITEMS = {items_json};
  var CATS = ["全部"].concat({cats_json});
  var curCat = "全部";
  var cart = {{}};

  function esc(s) {{
    return String(s || "").replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;").replace(/"/g,"&quot;");
  }}
  function renderCats() {{
    document.getElementById("cats").innerHTML = CATS.map(function (c) {{
      return '<div class="cat' + (c === curCat ? ' on' : '') + '" data-cat="' + esc(c) + '">' + esc(c) + '</div>';
    }}).join("");
  }}
  function renderList() {{
    var kw = (document.getElementById("q").value || "").trim().toLowerCase();
    var filtered = ITEMS.filter(function (it) {{
      if (curCat !== "全部" && it.category !== curCat) return false;
      if (kw && (it.name + " " + (it.description || "")).toLowerCase().indexOf(kw) === -1) return false;
      return true;
    }});
    document.getElementById("list").innerHTML = filtered.map(function (it) {{
      var n = cart[it.id] || 0;
      var specTxt = (it.specs && it.specs.length) ? ("规格：" + it.specs.join(" / ")) : (it.description || it.category);
      return '<div class="card"><div><div class="cname">' + esc(it.name) + '</div>' +
        '<div class="cdesc">' + esc(specTxt) + '</div>' +
        '<div class="cprice">¥' + Number(it.price_yuan).toFixed(2) + '</div></div>' +
        '<div class="ctrl">' +
        (n > 0 ? '<button class="qbtn" data-dec="' + esc(it.id) + '">-</button><span class="qnum">' + n + '</span>' : '') +
        '<button class="qbtn add" data-inc="' + esc(it.id) + '">+</button></div></div>';
    }}).join("");
  }}
  function renderTotal() {{
    var sum = 0, cnt = 0;
    ITEMS.forEach(function (it) {{
      var n = cart[it.id] || 0;
      if (n > 0) {{ sum += n * Number(it.price_yuan); cnt += n; }}
    }});
    document.getElementById("total").textContent = "¥" + sum.toFixed(2) + (cnt > 0 ? ("（" + cnt + "件）") : "");
    document.getElementById("submitBtn").disabled = cnt === 0;
  }}
  document.getElementById("cats").addEventListener("click", function (e) {{
    var el = e.target.closest("[data-cat]");
    if (!el) return;
    curCat = el.getAttribute("data-cat");
    renderCats(); renderList();
  }});
  document.getElementById("q").addEventListener("input", renderList);
  document.getElementById("list").addEventListener("click", function (e) {{
    var inc = e.target.closest("[data-inc]");
    var dec = e.target.closest("[data-dec]");
    if (inc) {{ var id = inc.getAttribute("data-inc"); cart[id] = (cart[id] || 0) + 1; }}
    if (dec) {{ var id = dec.getAttribute("data-dec"); cart[id] = Math.max(0, (cart[id] || 0) - 1); }}
    renderList(); renderTotal();
  }});
  document.getElementById("submitBtn").addEventListener("click", function () {{
    var lines = [], sum = 0;
    ITEMS.forEach(function (it) {{
      var n = cart[it.id] || 0;
      if (n > 0) {{ lines.push(it.name + " x" + n); sum += n * Number(it.price_yuan); }}
    }});
    if (!lines.length) return;
    var summary = lines.join("、") + "（合计约 ¥" + sum.toFixed(2) + "）";
    document.getElementById("status").textContent = "已发送至建木商号备单：" + summary;
    if (window.baize && window.baize.ask) {{
      window.baize.ask("请用 jianmu_merchant_call 帮我向「" + SHOP + "」商号备单：" + summary + "，不要代我确认付款，等我在确认卡拍板。");
    }}
  }});
  renderCats(); renderList(); renderTotal();
}})();
</script>
</body>
</html>"#
    )
}

fn render_dual_qr_poster_html(profile: &StoreProfile, item_count: usize) -> String {
    let title = html_escape(&profile.title);
    let tagline = html_escape(if profile.tagline.is_empty() {
        "零平台抽成直连点单 · 现做更实惠"
    } else {
        &profile.tagline
    });
    let wx_qr = if profile.directory_join_url.trim().is_empty() {
        "<div class=\"empty\">配置 --directory-join-url 后自动生成黄页微信入口码</div>".to_string()
    } else {
        render_qr_svg(profile.directory_join_url.trim())
    };
    let agent_qr = if profile.agent_uri.trim().is_empty() {
        "<div class=\"empty\">配置 --agent-uri 后自动生成商号 agent:// 码</div>".to_string()
    } else {
        render_qr_svg(profile.agent_uri.trim())
    };
    let wx_url = html_escape(&profile.directory_join_url);
    let agent_url = html_escape(&profile.agent_uri);

    format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<title>{title} · 前台双码桌贴</title>
<style>
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{ font-family: -apple-system, BlinkMacSystemFont, "PingFang SC", sans-serif; background: #f3f4f6; padding: 28px; color: #111827; }}
  .poster {{ max-width: 780px; margin: 0 auto; background: #fff; border-radius: 24px; padding: 36px; box-shadow: 0 12px 32px rgba(0,0,0,0.08); }}
  .hdr {{ text-align: center; margin-bottom: 28px; }}
  .hdr h1 {{ font-size: 36px; font-weight: 800; }}
  .hdr p {{ font-size: 16px; color: #4b5563; margin-top: 8px; }}
  .cols {{ display: grid; grid-template-columns: 1fr 1fr; gap: 24px; }}
  .box {{ border: 2px solid #e5e7eb; border-radius: 18px; padding: 22px; text-align: center; }}
  .box.wx {{ border-color: #07c160; background: #f0fdf4; }}
  .box h2 {{ font-size: 20px; font-weight: 700; margin-bottom: 6px; }}
  .box .hint {{ font-size: 13px; color: #4b5563; margin-bottom: 14px; }}
  .qr {{ width: 220px; height: 220px; margin: 0 auto 12px; background: #fff; padding: 10px; border-radius: 12px; border: 1px solid #e5e7eb; display: flex; align-items: center; justify-content: center; }}
  .qr svg {{ width: 100%; height: 100%; }}
  .empty {{ font-size: 13px; color: #9ca3af; padding: 12px; }}
  .uri {{ font-size: 11px; color: #6b7280; word-break: break-all; }}
  .foot {{ text-align: center; margin-top: 24px; font-size: 13px; color: #6b7280; }}
</style>
</head>
<body>
  <div class="poster">
    <div class="hdr">
      <h1>{title}</h1>
      <p>{tagline}（在售 {item_count} 款）</p>
    </div>
    <div class="cols">
      <div class="box wx">
        <h2>微信扫码直接点单</h2>
        <div class="hint">普通用户无需换手机/下 App · 经黄页白泽直连本店</div>
        <div class="qr">{wx_qr}</div>
        <div class="uri">{wx_url}</div>
      </div>
      <div class="box">
        <h2>白泽手机扫码收商号</h2>
        <div class="hint">一码双态：直连店小二 + 一键装本店点单小程序</div>
        <div class="qr">{agent_qr}</div>
        <div class="uri">{agent_url}</div>
      </div>
    </div>
    <div class="foot">由白泽商号机一键搬店自动生成 · 根注册局 Ed25519 验签 · 强制 TLS 加密直连</div>
  </div>
</body>
</html>"#
    )
}

fn write_atomic(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Summary helper for CLI / agent tool callers to inspect a generated shop bundle.
pub fn summarize_bundle(report: &ShopBundleReport) -> HashMap<&'static str, Value> {
    let mut map = HashMap::new();
    map.insert("shopDir", json!(report.shop_dir));
    map.insert("title", json!(report.title));
    map.insert("sourcePlatform", json!(report.source_platform));
    map.insert("itemCount", json!(report.item_count));
    map.insert("categories", json!(report.categories));
    map.insert("filesWritten", json!(report.files_written));
    map.insert("registeredMerchantId", json!(report.registered_merchant_id));
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_json_text_import_and_storefront_bundle_generation_work() {
        let tmp = tempfile::tempdir().unwrap();

        // 1. Track C: Meituan/Taobao Chinese CSV export (with UTF-8 BOM + quoted specs)
        let csv_path = tmp.path().join("meituan_export.csv");
        std::fs::write(
            &csv_path,
            "\u{feff}商品名称,分类,售价,原价,规格,库存,描述\n\
             招牌红烧牛肉面,面食,¥26.00,32.00,\"微辣/中辣/特辣\",50,现熬牛骨汤\n\
             手打柠檬茶,饮品,14.5元,,\"少冰/去冰\",99,香水柠檬现捶\n",
        )
        .unwrap();
        let (_, plat, items) = import_from_file(&csv_path, None).unwrap();
        assert_eq!(plat, SourcePlatform::Meituan);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "招牌红烧牛肉面");
        assert_eq!(items[0].price_yuan, 26.0);
        assert_eq!(items[0].specs, vec!["微辣", "中辣", "特辣"]);
        assert_eq!(items[1].price_yuan, 14.5);

        // 2. Track D: Plain-text wall menu
        let txt_items = import_from_text(
            "【川味盖饭】\n鱼香肉丝饭（微辣/不辣） 22\n回锅肉饭 ¥25.5\n# 小菜\n拍黄瓜 9元\n",
            SourcePlatform::Generic,
        )
        .unwrap();
        assert_eq!(txt_items.len(), 3);
        assert_eq!(txt_items[0].category, "川味盖饭");
        assert_eq!(txt_items[0].specs, vec!["微辣", "不辣"]);
        assert_eq!(txt_items[2].category, "小菜");
        assert_eq!(txt_items[2].price_yuan, 9.0);

        // 3. Generate complete merchant storefront bundle
        let shop_dir = tmp.path().join("shop");
        let profile = StoreProfile {
            title: "老张牛肉面".into(),
            tagline: "现熬牛骨汤 · 30分钟送达".into(),
            category: "food".into(),
            city: "深圳".into(),
            address: "南山区科技园".into(),
            hours: "09:00-22:30".into(),
            delivery_note: "3公里免配送费".into(),
            phone: String::new(),
            source_platform: SourcePlatform::Meituan,
            source_url: String::new(),
            directory_id: "sz-food-alexa".into(),
            directory_join_url: "https://food.sz.example/join".into(),
            agent_uri: "agent://noodle.example.com:8443/merchant_clerk".into(),
            app_manifest_url: Some("https://noodle.example.com/app/app.json".into()),
        };
        let rep = write_shop_bundle(&shop_dir, &profile, &items).unwrap();
        assert_eq!(rep.item_count, 2);
        assert!(shop_dir.join("SHOP.md").is_file());
        assert!(shop_dir.join("menu.json").is_file());
        let app_json: Value =
            serde_json::from_str(&std::fs::read_to_string(shop_dir.join("app/app.json")).unwrap())
                .unwrap();
        assert_eq!(app_json["spec"], "baize.app.v1");
        assert_eq!(app_json["kind"], "web");
        let app_html = std::fs::read_to_string(shop_dir.join("app/index.html")).unwrap();
        assert!(app_html.contains("招牌红烧牛肉面") && app_html.contains("jianmu_merchant_call"));
        let poster_html = std::fs::read_to_string(shop_dir.join("poster.html")).unwrap();
        assert!(poster_html.matches("<svg ").count() == 2, "poster must render both WeChat and agent:// SVG QRs");
        let gw_toml = std::fs::read_to_string(shop_dir.join("gateway-merchant.toml")).unwrap();
        assert!(gw_toml.contains("uds_agent = \"merchant_clerk\""));
        assert!(gw_toml.contains("auto_approve_agents = [\"merchant_clerk\"]"));
        assert!(gw_toml.contains("recommended_directories = [\"sz-food-alexa\"]"));
        // Verify self-certifying P2P MerchantManifest was signed & written cleanly
        let manifest: baize_acp::MerchantManifest =
            serde_json::from_str(&std::fs::read_to_string(shop_dir.join("manifest.json")).unwrap())
                .unwrap();
        assert!(baize_acp::verify_merchant_manifest(&manifest, chrono::Utc::now().timestamp()).is_ok());

        // 4. Negative: empty menu or empty file must fail cleanly
        let empty = tmp.path().join("empty.csv");
        std::fs::write(&empty, "").unwrap();
        assert!(import_from_file(&empty, None).is_err());
        assert!(write_shop_bundle(&shop_dir, &profile, &[]).is_err());

        // 5. Top-5 Platform deep JSON extractors (Meituan food_spu_tags + Douyin sale_price_fen + incremental merge!)
        let mt_json = tmp.path().join("meituan_backend.json");
        std::fs::write(
            &mt_json,
            r#"{"shopName":"川渝老灶","food_spu_tags":[{"name":"招牌热菜","spus":[{"id":"spu1","name":"毛血旺","skus":[{"spec":"中份","price":48.0},{"spec":"大份","price":68.0}]}]}]}"#,
        )
        .unwrap();
        let (mt_title, mt_plat, mt_items) = import_from_file(&mt_json, None).unwrap();
        assert_eq!(mt_title.as_deref(), Some("川渝老灶"));
        assert_eq!(mt_plat, SourcePlatform::Meituan);
        assert_eq!(mt_items.len(), 1);
        assert_eq!(mt_items[0].price_yuan, 48.0);
        assert_eq!(mt_items[0].specs, vec!["中份", "大份"]);

        let dy_json = tmp.path().join("douyin_laike.json");
        std::fs::write(
            &dy_json,
            r#"{"product_list":[{"id":"dy_1","product_name":"双人烤鱼套餐","sale_price_fen":9990}]}"#,
        )
        .unwrap();
        let (_, dy_plat, dy_items) = import_from_file(&dy_json, None).unwrap();
        assert_eq!(dy_plat, SourcePlatform::Douyin);
        assert_eq!(dy_items[0].price_yuan, 99.9);

        // Incremental merge updates price without duplicating SKU
        let mut updated = mt_items.clone();
        updated[0].price_yuan = 52.0;
        let merged = merge_menu_items(mt_items, updated);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].price_yuan, 52.0);
    }
}
