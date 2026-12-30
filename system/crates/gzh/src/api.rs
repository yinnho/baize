//! Pure-Rust WeChat Official Account (`api.weixin.qq.com`) client.
//!
//! Inherits every real-world lesson from `gzh-post`, `gzh-image`, `wechat-oa-post`, and `wechat-oa`:
//! - `POST /cgi-bin/stable_token` (does not clobber tokens of other systems sharing the same AppID)
//! - Auto 40001 token refresh & retry
//! - Raw UTF-8 JSON bodies (prevents `\uXXXX` literal mojibake in `newspic` drafts)
//! - Explicit Chinese diagnosis for 40164 (IP whitelist), 40013/40125 (creds), 48001 (unverified)
//! - `draft/delete` (NOT `del`)

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::http::{
    https_get, https_get_with_headers, https_post_json_with_headers,
    https_post_multipart_file_with_headers,
};
use crate::store::{
    clear_cached_token, load_cached_token, load_secret, save_cached_token, GzhAccount,
};

const WX_HOST: &str = "api.weixin.qq.com";
const DEFAULT_RELAY_DOMAIN: &str = "relay.aginx.net";
const DEFAULT_RELAY_CONFIG_PATH: &str = "/etc/aginx/config.toml";
const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct AgxConfigFile {
    relay: Option<RelaySection>,
}

#[derive(Debug, Deserialize)]
struct RelaySection {
    #[serde(default)]
    id: String,
    #[serde(default)]
    device_secret: String,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    server: String,
}

#[derive(Debug, Clone)]
pub struct RelayConfig {
    pub id: String,
    pub device_secret: String,
    pub domain: String,
}

fn relay_config_path() -> PathBuf {
    if let Ok(p) = std::env::var("BAIZE_RELAY_CONFIG")
        && !p.trim().is_empty()
    {
        return PathBuf::from(p);
    }
    PathBuf::from(DEFAULT_RELAY_CONFIG_PATH)
}

pub fn load_relay_config(domain_override: Option<&str>) -> Result<RelayConfig> {
    let cfg_path = relay_config_path();
    let raw = fs::read_to_string(&cfg_path).with_context(|| {
        format!(
            "读取中继器配置失败（{}）：请确认设备已配对 aginx-relay",
            cfg_path.display()
        )
    })?;
    let parsed: AgxConfigFile = toml::from_str(&raw)
        .with_context(|| format!("解析 {} 失败", cfg_path.display()))?;
    let sec = parsed
        .relay
        .ok_or_else(|| anyhow!("{} 缺少 [relay] 配置段", cfg_path.display()))?;
    let id = sec.id.trim().to_string();
    let device_secret = sec.device_secret.trim().to_string();
    if id.is_empty() || device_secret.is_empty() {
        bail!("{} 的 [relay] 缺少 id 或 device_secret", cfg_path.display());
    }
    let domain = domain_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            let d = sec.domain.trim();
            if !d.is_empty() {
                return Some(d.to_string());
            }
            let s = sec.server.trim();
            if !s.is_empty() {
                let host = s
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .split(':')
                    .next()
                    .unwrap_or("")
                    .trim();
                if !host.is_empty() {
                    return Some(host.to_string());
                }
            }
            None
        })
        .unwrap_or_else(|| DEFAULT_RELAY_DOMAIN.to_string());
    Ok(RelayConfig {
        id,
        device_secret,
        domain,
    })
}

struct WxRoute {
    host: String,
    path_prefix: &'static str,
    headers: Vec<(&'static str, String)>,
    transport_proxy: String,
}

impl WxRoute {
    fn full_path(&self, cgi_path: &str) -> String {
        format!("{}{}", self.path_prefix, cgi_path)
    }

    fn header_refs(&self) -> Vec<(&str, &str)> {
        self.headers.iter().map(|(k, v)| (*k, v.as_str())).collect()
    }
}

fn resolve_wx_route(proxy: &str) -> Result<WxRoute> {
    let p = proxy.trim();
    if p.eq_ignore_ascii_case("system") {
        let sys_proxy = crate::http::read_system_proxy_url();
        if sys_proxy.is_empty() {
            bail!("尚未在「设置 → 网络代理」中配置系统代理，请先配置或切回手机直连 / 自定义代理");
        }
        return Ok(WxRoute {
            host: WX_HOST.to_string(),
            path_prefix: "",
            headers: Vec::new(),
            transport_proxy: sys_proxy,
        });
    }
    if p.eq_ignore_ascii_case("relay") {
        let cfg = load_relay_config(None)?;
        return Ok(WxRoute {
            host: cfg.domain,
            path_prefix: "/wxapi",
            headers: vec![
                ("X-Baize-Device-Id", cfg.id),
                ("X-Baize-Device-Secret", cfg.device_secret),
            ],
            transport_proxy: String::new(),
        });
    }
    if let Some(domain) = p.strip_prefix("relay://") {
        let cfg = load_relay_config(Some(domain.trim().trim_end_matches('/')))?;
        return Ok(WxRoute {
            host: cfg.domain,
            path_prefix: "/wxapi",
            headers: vec![
                ("X-Baize-Device-Id", cfg.id),
                ("X-Baize-Device-Secret", cfg.device_secret),
            ],
            transport_proxy: String::new(),
        });
    }
    Ok(WxRoute {
        host: WX_HOST.to_string(),
        path_prefix: "",
        headers: Vec::new(),
        transport_proxy: p.to_string(),
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct MaterialItem {
    pub media_id: String,
    pub name: String,
    pub url: String,
    pub update_time: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DraftSummary {
    pub media_id: String,
    pub title: String,
    pub author: String,
    pub digest: String,
    pub article_type: String,
    pub thumb_media_id: String,
    pub thumb_url: String,
    pub item_count: usize,
    pub update_time: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DraftDetail {
    pub media_id: String,
    pub articles: Vec<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublishedSummary {
    pub article_id: String,
    pub title: String,
    pub author: String,
    pub digest: String,
    pub url: String,
    pub update_time: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublishStatusInfo {
    pub publish_id: String,
    pub publish_status: i64,
    pub status_label: String,
    pub article_id: String,
    pub article_url: String,
}

pub fn format_wechat_err(api: &str, code: i64, msg: &str) -> String {
    match code {
        40164 => {
            // Typical errmsg: "invalid ip 1.2.3.4 ipv6 ::ffff:1.2.3.4, not in whitelist rid: ..."
            let ip_hint = msg
                .split_whitespace()
                .skip_while(|w| *w != "ip")
                .nth(1)
                .unwrap_or("当前出口 IP");
            format!(
                "微信 IP 白名单拦截 (40164)：出口 IP `{ip_hint}` 未加入该公众号白名单。建议将该号切为「中继固定 IP（relay）」，并在 mp.weixin.qq.com「设置与开发→基本配置→IP 白名单」添加固定 IP `{ip_hint}`。"
            )
        }
        40013 => format!("公众号 AppID 无效 (40013)：请核对 mp.weixin.qq.com 基本配置中的 AppID ({msg})"),
        40125 => format!("公众号 AppSecret 无效 (40125)：请核对或重置 AppSecret ({msg})"),
        48001 => {
            if api.contains("freepublish") {
                format!(
                    "接口未授权 (48001)：未认证公众号不支持通过 API 直接发表（freepublish）；草稿已安全保存在微信后台草稿箱，请到 mp.weixin.qq.com 手动点「发表」。({msg})"
                )
            } else {
                format!(
                    "接口 {api} 未授权 (48001)：微信后台未向该公众号开放草稿箱/素材库 API 权限（常见原因：未完成微信认证或年审已过期，请登录 mp.weixin.qq.com「设置与开发→接口权限」查看）。({msg})"
                )
            }
        }
        40001 => format!("access_token 已失效 (40001)：{msg}"),
        40007 => format!("素材 media_id 无效 (40007)：请确认封面或图片素材属于当前公众号 ({msg})"),
        45009 => format!("公众号今日 API 调用已达上限 (45009)：{msg}"),
        _ => format!("微信接口 {api} 返回错误 ({code}): {msg}"),
    }
}

fn parse_wx_json(api: &str, status: u16, raw: &str) -> Result<Value> {
    if status >= 400 {
        bail!("微信接口 {api} HTTP {status}: {}", raw.chars().take(200).collect::<String>());
    }
    let val: Value = serde_json::from_str(raw).with_context(|| {
        format!(
            "微信接口 {api} 返回非 JSON：{}",
            raw.chars().take(160).collect::<String>()
        )
    })?;
    if let Some(code) = val.get("errcode").and_then(|v| v.as_i64())
        && code != 0
    {
        let msg = val.get("errmsg").and_then(|v| v.as_str()).unwrap_or("");
        bail!("{}", format_wechat_err(api, code, msg));
    }
    Ok(val)
}

fn errcode_of(val: &Value) -> Option<i64> {
    val.get("errcode").and_then(|v| v.as_i64()).filter(|&c| c != 0)
}

/// Fetch or reuse cached `stable_token` for one Official Account.
pub fn fetch_stable_token(
    home: &Path,
    acc: &GzhAccount,
    secret_override: Option<&str>,
    force_refresh: bool,
) -> Result<(String, u64)> {
    if !force_refresh
        && secret_override.is_none()
        && let Some(cached) = load_cached_token(home, &acc.id)
    {
        return Ok((cached, 7200));
    }
    let secret = match secret_override {
        Some(s) => s.to_string(),
        None => load_secret(home, &acc.id)?,
    };
    let payload = json!({
        "grant_type": "client_credential",
        "appid": acc.appid,
        "secret": secret,
        "force_refresh": force_refresh,
    });
    let route = resolve_wx_route(&acc.proxy)?;
    let hdrs = route.header_refs();
    let resp = https_post_json_with_headers(
        &route.host,
        &route.full_path("/cgi-bin/stable_token"),
        &hdrs,
        &payload,
        &route.transport_proxy,
    )
    .context("请求微信 stable_token 失败")?;
    let val = parse_wx_json("stable_token", resp.status, &resp.text())?;
    let token = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("微信 stable_token 响应缺少 access_token"))?
        .to_string();
    let expires_in = val
        .get("expires_in")
        .and_then(|v| v.as_u64())
        .unwrap_or(7200);
    if secret_override.is_none() {
        let _ = save_cached_token(home, &acc.id, &token, expires_in);
    }
    Ok((token, expires_in))
}

/// Execute a JSON POST against `api.weixin.qq.com` with automatic 40001 token refresh & retry.
fn wx_post_json_authed(
    home: &Path,
    acc: &GzhAccount,
    endpoint: &str,
    payload: &Value,
) -> Result<Value> {
    let route = resolve_wx_route(&acc.proxy)?;
    let hdrs = route.header_refs();
    let (token, _) = fetch_stable_token(home, acc, None, false)?;
    let path = route.full_path(&format!("{endpoint}?access_token={token}"));
    let resp = https_post_json_with_headers(&route.host, &path, &hdrs, payload, &route.transport_proxy)?;
    let text = resp.text();
    if let Ok(val) = serde_json::from_str::<Value>(&text)
        && errcode_of(&val) == Some(40001)
    {
        clear_cached_token(home, &acc.id);
        let (fresh, _) = fetch_stable_token(home, acc, None, true)?;
        let path2 = route.full_path(&format!("{endpoint}?access_token={fresh}"));
        let resp2 =
            https_post_json_with_headers(&route.host, &path2, &hdrs, payload, &route.transport_proxy)?;
        return parse_wx_json(endpoint, resp2.status, &resp2.text());
    }
    parse_wx_json(endpoint, resp.status, &text)
}

fn read_image_file(path: &str) -> Result<(String, &'static str, Vec<u8>)> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        bail!("图片路径不能为空");
    }
    let p = Path::new(trimmed);
    let fname = p
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("image.png");
    if fname == ".secret" || fname.ends_with(".secret") || trimmed.contains("/.secret") {
        bail!("安全限制：禁止读取凭证文件：{trimmed}");
    }
    if !p.is_file() {
        bail!("图片文件不存在：{trimmed}");
    }
    let data = fs::read(p).with_context(|| format!("读取图片失败：{trimmed}"))?;
    if data.is_empty() {
        bail!("图片文件为空：{trimmed}");
    }
    if data.len() > MAX_IMAGE_BYTES {
        bail!("图片超过微信 10 MB 限制：{trimmed}");
    }
    let mime = match p
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        _ => "image/png",
    };
    Ok((fname.to_string(), mime, data))
}

/// Upload permanent image material (`POST /cgi-bin/material/add_material?type=image`)
/// for cover `thumb_media_id` or `newspic` image list.
pub fn upload_permanent_image(
    home: &Path,
    acc: &GzhAccount,
    file_path: &str,
) -> Result<(String, String)> {
    let (fname, mime, bytes) = read_image_file(file_path)?;
    let route = resolve_wx_route(&acc.proxy)?;
    let hdrs = route.header_refs();
    let (token, _) = fetch_stable_token(home, acc, None, false)?;
    let path = route.full_path(&format!(
        "/cgi-bin/material/add_material?access_token={token}&type=image"
    ));
    let resp = https_post_multipart_file_with_headers(
        &route.host,
        &path,
        &hdrs,
        "media",
        &fname,
        mime,
        &bytes,
        &route.transport_proxy,
    )?;
    let text = resp.text();
    let val = if let Ok(v) = serde_json::from_str::<Value>(&text)
        && errcode_of(&v) == Some(40001)
    {
        clear_cached_token(home, &acc.id);
        let (fresh, _) = fetch_stable_token(home, acc, None, true)?;
        let path2 = route.full_path(&format!(
            "/cgi-bin/material/add_material?access_token={fresh}&type=image"
        ));
        let resp2 = https_post_multipart_file_with_headers(
            &route.host,
            &path2,
            &hdrs,
            "media",
            &fname,
            mime,
            &bytes,
            &route.transport_proxy,
        )?;
        parse_wx_json("material/add_material", resp2.status, &resp2.text())?
    } else {
        parse_wx_json("material/add_material", resp.status, &text)?
    };
    let media_id = val
        .get("media_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("上传永久素材成功但缺少 media_id"))?
        .to_string();
    let url = val
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Ok((media_id, url))
}

/// Upload inline article image (`POST /cgi-bin/media/uploadimg`) returning `mmbiz` URL.
pub fn upload_article_image(home: &Path, acc: &GzhAccount, file_path: &str) -> Result<String> {
    let (fname, mime, bytes) = read_image_file(file_path)?;
    let route = resolve_wx_route(&acc.proxy)?;
    let hdrs = route.header_refs();
    let (token, _) = fetch_stable_token(home, acc, None, false)?;
    let path = route.full_path(&format!("/cgi-bin/media/uploadimg?access_token={token}"));
    let resp = https_post_multipart_file_with_headers(
        &route.host,
        &path,
        &hdrs,
        "media",
        &fname,
        mime,
        &bytes,
        &route.transport_proxy,
    )?;
    let text = resp.text();
    let val = if let Ok(v) = serde_json::from_str::<Value>(&text)
        && errcode_of(&v) == Some(40001)
    {
        clear_cached_token(home, &acc.id);
        let (fresh, _) = fetch_stable_token(home, acc, None, true)?;
        let path2 = route.full_path(&format!("/cgi-bin/media/uploadimg?access_token={fresh}"));
        let resp2 = https_post_multipart_file_with_headers(
            &route.host,
            &path2,
            &hdrs,
            "media",
            &fname,
            mime,
            &bytes,
            &route.transport_proxy,
        )?;
        parse_wx_json("media/uploadimg", resp2.status, &resp2.text())?
    } else {
        parse_wx_json("media/uploadimg", resp.status, &text)?
    };
    let url = val
        .get("url")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("上传正文图片成功但缺少 url"))?
        .to_string();
    Ok(url)
}

pub fn list_image_materials(
    home: &Path,
    acc: &GzhAccount,
    count: usize,
) -> Result<(usize, Vec<MaterialItem>)> {
    let body = json!({
        "type": "image",
        "offset": 0,
        "count": count.clamp(1, 20),
    });
    let val = wx_post_json_authed(home, acc, "/cgi-bin/material/batchget_material", &body)?;
    let total = val.get("total_count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let mut items = Vec::new();
    if let Some(arr) = val.get("item").and_then(|v| v.as_array()) {
        for it in arr {
            items.push(MaterialItem {
                media_id: it.get("media_id").and_then(|v| v.as_str()).unwrap_or("").into(),
                name: it.get("name").and_then(|v| v.as_str()).unwrap_or("").into(),
                url: it.get("url").and_then(|v| v.as_str()).unwrap_or("").into(),
                update_time: it.get("update_time").and_then(|v| v.as_u64()).unwrap_or(0),
            });
        }
    }
    Ok((total, items))
}

#[allow(clippy::too_many_arguments)]
pub fn draft_add_article(
    home: &Path,
    acc: &GzhAccount,
    title: &str,
    author: &str,
    digest: &str,
    content_html: &str,
    thumb_media_id: &str,
    need_open_comment: u8,
) -> Result<String> {
    let mut article = json!({
        "title": title.trim(),
        "author": author.trim(),
        "digest": digest.trim(),
        "content": content_html,
        "thumb_media_id": thumb_media_id.trim(),
        "need_open_comment": need_open_comment,
        "only_fans_can_comment": 0,
    });
    if digest.trim().is_empty()
        && let Some(obj) = article.as_object_mut()
    {
        obj.remove("digest");
    }
    let body = json!({ "articles": [article] });
    let val = wx_post_json_authed(home, acc, "/cgi-bin/draft/add", &body)?;
    val.get("media_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or_else(|| anyhow!("新建图文草稿成功但缺少 media_id"))
}

/// Create a WeChat Official Account `newspic` (贴图/小绿书) draft (`gzh-image` flow).
pub fn draft_add_newspic(
    home: &Path,
    acc: &GzhAccount,
    title: &str,
    content_text: &str,
    image_media_ids: &[String],
    need_open_comment: u8,
) -> Result<String> {
    if image_media_ids.is_empty() {
        bail!("小绿书贴图草稿至少需要 1 张图片素材");
    }
    let img_list: Vec<Value> = image_media_ids
        .iter()
        .map(|id| json!({ "image_media_id": id }))
        .collect();
    let body = json!({
        "articles": [{
            "article_type": "newspic",
            "title": title.trim(),
            "content": content_text,
            "need_open_comment": need_open_comment,
            "only_fans_can_comment": 0,
            "image_info": {
                "image_list": img_list
            }
        }]
    });
    let val = wx_post_json_authed(home, acc, "/cgi-bin/draft/add", &body)?;
    val.get("media_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or_else(|| anyhow!("新建小绿书草稿成功但缺少 media_id"))
}

pub fn draft_batchget(
    home: &Path,
    acc: &GzhAccount,
    count: usize,
) -> Result<(usize, Vec<DraftSummary>)> {
    let body = json!({
        "offset": 0,
        "count": count.clamp(1, 20),
        "no_content": 1,
    });
    let val = wx_post_json_authed(home, acc, "/cgi-bin/draft/batchget", &body)?;
    let total = val.get("total_count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let mut out = Vec::new();
    if let Some(arr) = val.get("item").and_then(|v| v.as_array()) {
        for it in arr {
            let media_id = it
                .get("media_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let update_time = it.get("update_time").and_then(|v| v.as_u64()).unwrap_or(0);
            let news = it
                .pointer("/content/news_item")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let first = news.first();
            let title = first
                .and_then(|a| a.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("（无标题）")
                .to_string();
            let author = first
                .and_then(|a| a.get("author"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let digest = first
                .and_then(|a| a.get("digest"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let article_type = first
                .and_then(|a| a.get("article_type"))
                .and_then(|v| v.as_str())
                .unwrap_or("news")
                .to_string();
            let thumb_media_id = first
                .and_then(|a| a.get("thumb_media_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let thumb_url = first
                .and_then(|a| a.get("thumb_url"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            out.push(DraftSummary {
                media_id,
                title,
                author,
                digest,
                article_type,
                thumb_media_id,
                thumb_url,
                item_count: news.len(),
                update_time,
            });
        }
    }
    Ok((total, out))
}

pub fn draft_get(home: &Path, acc: &GzhAccount, media_id: &str) -> Result<DraftDetail> {
    let body = json!({ "media_id": media_id.trim() });
    let val = wx_post_json_authed(home, acc, "/cgi-bin/draft/get", &body)?;
    let articles = val
        .get("news_item")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(DraftDetail {
        media_id: media_id.trim().to_string(),
        articles,
    })
}

/// Swap ONLY the cover (`thumb_media_id`) on an existing draft via `draft/update`
/// (preserves body/title/author without creating duplicate drafts — `weixin-cover-swap-pipeline`).
pub fn draft_update_cover(
    home: &Path,
    acc: &GzhAccount,
    media_id: &str,
    index: usize,
    new_thumb_media_id: &str,
) -> Result<()> {
    let detail = draft_get(home, acc, media_id)?;
    let mut article = detail
        .articles
        .get(index)
        .cloned()
        .ok_or_else(|| anyhow!("草稿 {media_id} 中不存在第 {index} 篇图文"))?;
    if let Some(obj) = article.as_object_mut() {
        obj.insert(
            "thumb_media_id".to_string(),
            Value::String(new_thumb_media_id.trim().to_string()),
        );
        // Strip read-only fields returned by draft/get that draft/update rejects
        for ro in ["url", "thumb_url", "is_deleted"] {
            obj.remove(ro);
        }
    }
    let body = json!({
        "media_id": media_id.trim(),
        "index": index,
        "articles": article,
    });
    let _ = wx_post_json_authed(home, acc, "/cgi-bin/draft/update", &body)?;
    Ok(())
}

/// Delete a draft (`POST /cgi-bin/draft/delete` — strictly `delete`, never `del`).
pub fn draft_delete(home: &Path, acc: &GzhAccount, media_id: &str) -> Result<()> {
    let body = json!({ "media_id": media_id.trim() });
    let _ = wx_post_json_authed(home, acc, "/cgi-bin/draft/delete", &body)?;
    Ok(())
}

pub fn freepublish_submit(home: &Path, acc: &GzhAccount, media_id: &str) -> Result<String> {
    let body = json!({ "media_id": media_id.trim() });
    let val = wx_post_json_authed(home, acc, "/cgi-bin/freepublish/submit", &body)?;
    Ok(val
        .get("publish_id")
        .and_then(|v| {
            v.as_str()
                .map(String::from)
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        })
        .unwrap_or_default())
}

pub fn freepublish_get(
    home: &Path,
    acc: &GzhAccount,
    publish_id: &str,
) -> Result<PublishStatusInfo> {
    let body = json!({ "publish_id": publish_id.trim() });
    let val = wx_post_json_authed(home, acc, "/cgi-bin/freepublish/get", &body)?;
    let st = val
        .get("publish_status")
        .and_then(|v| v.as_i64())
        .unwrap_or(-1);
    let label = match st {
        0 => "发布成功",
        1 => "发布中（异步处理中）",
        2 => "原创审核失败",
        3 => "常规审核失败",
        4 => "平台审核不通过",
        5 => "成功后用户删除",
        6 => "成功后系统封禁",
        _ => "未知状态",
    };
    let article_id = val
        .get("article_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let article_url = val
        .pointer("/article_detail/item/0/article_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Ok(PublishStatusInfo {
        publish_id: publish_id.trim().to_string(),
        publish_status: st,
        status_label: label.to_string(),
        article_id,
        article_url,
    })
}

pub fn freepublish_batchget(
    home: &Path,
    acc: &GzhAccount,
    count: usize,
) -> Result<(usize, Vec<PublishedSummary>)> {
    let body = json!({
        "offset": 0,
        "count": count.clamp(1, 20),
        "no_content": 1,
    });
    let val = wx_post_json_authed(home, acc, "/cgi-bin/freepublish/batchget", &body)?;
    let total = val.get("total_count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let mut out = Vec::new();
    if let Some(arr) = val.get("item").and_then(|v| v.as_array()) {
        for it in arr {
            let article_id = it
                .get("article_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let update_time = it.get("update_time").and_then(|v| v.as_u64()).unwrap_or(0);
            let first = it
                .pointer("/content/news_item/0")
                .and_then(|v| v.as_object());
            out.push(PublishedSummary {
                article_id,
                title: first
                    .and_then(|o| o.get("title"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("（无标题）")
                    .to_string(),
                author: first
                    .and_then(|o| o.get("author"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                digest: first
                    .and_then(|o| o.get("digest"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                url: first
                    .and_then(|o| o.get("url"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                update_time,
            });
        }
    }
    Ok((total, out))
}

/// Probe the fixed egress IP of the paired `aginx-relay` server (`relay.aginx.net`).
pub fn detect_relay_egress_ip() -> Result<(String, String)> {
    let cfg = load_relay_config(None)?;
    let hdrs = [
        ("X-Baize-Device-Id", cfg.id.as_str()),
        ("X-Baize-Device-Secret", cfg.device_secret.as_str()),
    ];
    let resp = https_get_with_headers(&cfg.domain, "/wxapi/_egress_ip", &hdrs, "")
        .with_context(|| format!("连接中继器 {} 失败", cfg.domain))?;
    if resp.status != 200 {
        bail!(
            "中继器 {} 鉴权或接口返回 HTTP {}：{}",
            cfg.domain,
            resp.status,
            resp.text().chars().take(120).collect::<String>()
        );
    }
    let val: Value = serde_json::from_str(&resp.text())
        .with_context(|| format!("中继器 {} 返回非 JSON", cfg.domain))?;
    let ip = val
        .get("ip")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let relay = val
        .get("relay")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.domain)
        .to_string();
    if ip.is_empty() {
        bail!("中继器 {} 未返回出口 IP", cfg.domain);
    }
    Ok((ip, relay))
}

/// Detect the current public egress IP (direct or via proxy) to make WeChat 40164 IP whitelist
/// setup effortless from the Phone GZH Assistant UI.
pub fn detect_egress_ip(proxy: &str) -> Result<String> {
    for (host, path) in [
        ("api.ipify.org", "/"),
        ("ifconfig.me", "/ip"),
        ("icanhazip.com", "/"),
    ] {
        if let Ok(resp) = https_get(host, path, proxy)
            && resp.status == 200
        {
            let ip = resp.text().trim().to_string();
            if !ip.is_empty() && ip.len() <= 64 && !ip.contains('<') {
                return Ok(ip);
            }
        }
    }
    bail!("无法探测公网出口 IP（请检查网络连接或代理配置）")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_route_uses_config_credentials_and_direct_skips_relay() {
        let tmp = std::env::temp_dir().join(format!("baize-relay-cfg-{}.toml", std::process::id()));
        fs::write(
            &tmp,
            "[relay]\nid = \"phone1\"\ndevice_secret = \"test_secret_0123456789\"\n",
        )
        .unwrap();
        // Safety: test-only env var isolated to this unit test
        unsafe { std::env::set_var("BAIZE_RELAY_CONFIG", &tmp) };

        let r = resolve_wx_route("relay").unwrap();
        assert_eq!(r.host, "relay.aginx.net");
        assert_eq!(r.path_prefix, "/wxapi");
        assert_eq!(r.full_path("/cgi-bin/stable_token"), "/wxapi/cgi-bin/stable_token");
        assert_eq!(r.transport_proxy, "");
        assert_eq!(r.headers.len(), 2);
        assert_eq!(r.headers[0], ("X-Baize-Device-Id", "phone1".to_string()));
        assert_eq!(
            r.headers[1],
            ("X-Baize-Device-Secret", "test_secret_0123456789".to_string())
        );

        let d = resolve_wx_route("").unwrap();
        assert_eq!(d.host, "api.weixin.qq.com");
        assert_eq!(d.path_prefix, "");
        assert!(d.headers.is_empty());

        // Negative: missing relay secret fails cleanly
        fs::write(&tmp, "[relay]\nid = \"phone1\"\n").unwrap();
        assert!(resolve_wx_route("relay").is_err());

        unsafe { std::env::remove_var("BAIZE_RELAY_CONFIG") };
        let _ = fs::remove_file(&tmp);
    }
}
