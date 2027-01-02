//! Self-hosted WeChat iLink `/join` dynamic QR onboarding for Directory Providers.
//!
//! Architecture boundary (zero centralization):
//! - Each Directory Provider hosts and scales its OWN Baize machine(s) & WeChat iLink sessions.
//! - Ordinary WeChat users scan a static poster/table-tent QR pointing at `https://<dir>/join`;
//!   this endpoint dynamically calls iLink `get_bot_qrcode` on demand, renders an inline SVG QR,
//!   polls confirmation, and atomically writes a byte-compatible `session.json` (0600,
//!   `bind_agent = "directory_concierge"`) under `<weixin_dir>/senders/<uid>/session.json`.
//! - `aginx-channels` `SessionWatcher` hot-picks up the new session within 5 seconds and routes
//!   the visitor into the kernel-isolated multi-tenant `directory_concierge` sandbox.
//! - Optional `max_sessions` defaults to `0` (unlimited — completely up to the directory operator).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use chrono::Utc;
use qrcodegen::{QrCode, QrCodeEcc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const DEFAULT_ILINK_API_BASE: &str = "https://ilinkai.weixin.qq.com";
const ILINK_BOT_TYPE: &str = "3";

#[derive(Debug, Clone)]
pub struct ConciergeJoinService {
    pub directory_id: String,
    pub directory_name: String,
    pub weixin_dir: PathBuf,
    /// Optional operator-defined cap on active non-expired iLink sessions (0 = unlimited).
    pub max_sessions: usize,
    /// Optional per-guest daily turn quota (0 = unlimited).
    pub daily_turns_limit: usize,
    /// Optional overflow `/join` URL on a peer Baize node when `max_sessions` is reached (P1-4).
    pub overflow_join_url: Option<String>,
    pub ilink_api_base: String,
}

#[derive(Debug, Deserialize)]
struct QrCodeResp {
    qrcode: String,
    qrcode_img_content: String,
}

#[derive(Debug, Deserialize)]
struct QrStatusResp {
    status: String,
    #[serde(default)]
    bot_token: Option<String>,
    #[serde(default)]
    ilink_bot_id: Option<String>,
    #[serde(default)]
    baseurl: Option<String>,
    #[serde(default)]
    ilink_user_id: Option<String>,
    #[serde(default)]
    redirect_host: Option<String>,
}

/// Byte-compatible layout of `aginx-channels` `BotTokenFile`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeixinSessionFile {
    pub channel: String,
    pub sender_key: String,
    pub bot_id: String,
    pub bot_token: String,
    pub baseurl: String,
    pub ilink_bot_id: String,
    pub user_id: Option<String>,
    pub expires_at: i64,
    pub bind_agent: Option<String>,
    #[serde(default)]
    pub context_tokens: HashMap<String, String>,
}

/// Render crisp, self-contained inline SVG QR code with zero external assets.
pub fn render_qr_svg(text: &str) -> String {
    let Ok(qr) = QrCode::encode_text(text, QrCodeEcc::Medium) else {
        return String::new();
    };
    let size = qr.size();
    let border = 2;
    let dim = size + border * 2;
    let mut path = String::with_capacity((size * size) as usize * 8);
    for y in 0..size {
        for x in 0..size {
            if qr.get_module(x, y) {
                path.push_str(&format!("M{},{}h1v1h-1z", x + border, y + border));
            }
        }
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {dim} {dim}\" shape-rendering=\"crispEdges\">\
         <rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\
         <path d=\"{path}\" fill=\"#111111\"/></svg>"
    )
}

/// Strict HTTPS origin validator for Tencent WeChat iLink IDC redirects:
/// rejects userinfo (`@`), query strings (`?`), fragments (`#`), non-empty paths, or spoofed hosts.
fn is_strict_weixin_https_origin(url: &str) -> bool {
    let trimmed = url.trim().trim_end_matches('/');
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return false;
    };
    if rest.is_empty()
        || rest.contains('/')
        || rest.contains('?')
        || rest.contains('#')
        || rest.contains('@')
        || rest.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let host = rest.split(':').next().unwrap_or("").to_ascii_lowercase();
    if let Some(port) = rest.split_once(':').map(|(_, p)| p) {
        if port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
    }
    host.ends_with(".weixin.qq.com")
        && host.len() > ".weixin.qq.com".len()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

fn sanitize_sender_slug(raw: &str) -> String {
    let mut out: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@') {
                c
            } else {
                '_'
            }
        })
        .take(96)
        .collect();
    while out.starts_with('.') {
        out.remove(0);
    }
    if out.is_empty() {
        format!("guest_{}", Utc::now().timestamp_millis())
    } else {
        out
    }
}

pub fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

impl ConciergeJoinService {
    pub fn new(
        directory_id: String,
        directory_name: String,
        weixin_dir: PathBuf,
        max_sessions: usize,
        ilink_api_base: String,
    ) -> Self {
        Self::new_with_options(
            directory_id,
            directory_name,
            weixin_dir,
            max_sessions,
            0,
            None,
            ilink_api_base,
        )
    }

    pub fn new_with_options(
        directory_id: String,
        directory_name: String,
        weixin_dir: PathBuf,
        max_sessions: usize,
        daily_turns_limit: usize,
        overflow_join_url: Option<String>,
        ilink_api_base: String,
    ) -> Self {
        let svc = Self {
            directory_id,
            directory_name,
            weixin_dir,
            max_sessions,
            daily_turns_limit,
            overflow_join_url: overflow_join_url.filter(|s| !s.trim().is_empty()),
            ilink_api_base: ilink_api_base.trim_end_matches('/').to_string(),
        };
        svc.ensure_concierge_channel_toml();
        svc
    }

    /// Non-destructively ensure `<weixin_dir>/channel.toml` enables `concierge_mode = true`
    /// even on an ALREADY-INITIALIZED personal Baize phone (fixes P0-3!).
    pub fn ensure_concierge_channel_toml(&self) {
        if std::fs::create_dir_all(&self.weixin_dir).is_err() {
            return;
        }
        let path = self.weixin_dir.join("channel.toml");
        if !path.exists() {
            let body = format!(
                "# Auto-seeded by baize-registry operator/concierge\n\
                 type = \"weixin\"\n\
                 default_agent = \"system\"\n\n\
                 [policy]\n\
                 bound_only = true\n\
                 concierge_mode = true\n\
                 max_concierge_sessions = {}\n\
                 daily_turns_limit = {}\n",
                self.max_sessions, self.daily_turns_limit
            );
            let _ = std::fs::write(&path, body);
            return;
        }
        let Ok(existing) = std::fs::read_to_string(&path) else {
            return;
        };
        let mut lines: Vec<String> = existing.lines().map(str::to_string).collect();
        let mut has_policy = false;
        let mut in_policy = false;
        let mut updated_mode = false;
        let mut updated_max = false;
        let mut updated_daily = false;
        let mut policy_end_idx = lines.len();

        for i in 0..lines.len() {
            let t = lines[i].trim();
            if t.starts_with('[') && t.ends_with(']') {
                if in_policy {
                    policy_end_idx = i;
                    in_policy = false;
                }
                if t == "[policy]" {
                    has_policy = true;
                    in_policy = true;
                }
                continue;
            }
            if in_policy {
                if t.starts_with("concierge_mode") {
                    lines[i] = "concierge_mode = true".to_string();
                    updated_mode = true;
                } else if t.starts_with("max_concierge_sessions") {
                    lines[i] = format!("max_concierge_sessions = {}", self.max_sessions);
                    updated_max = true;
                } else if t.starts_with("daily_turns_limit") {
                    lines[i] = format!("daily_turns_limit = {}", self.daily_turns_limit);
                    updated_daily = true;
                }
            }
        }
        if in_policy {
            policy_end_idx = lines.len();
        }
        let mut insert_block = Vec::new();
        if !has_policy {
            insert_block.push(String::new());
            insert_block.push("[policy]".to_string());
        }
        if !updated_mode {
            insert_block.push("concierge_mode = true".to_string());
        }
        if !updated_max {
            insert_block.push(format!("max_concierge_sessions = {}", self.max_sessions));
        }
        if !updated_daily && self.daily_turns_limit > 0 {
            insert_block.push(format!("daily_turns_limit = {}", self.daily_turns_limit));
        }
        if !insert_block.is_empty() {
            for (offset, l) in insert_block.into_iter().enumerate() {
                lines.insert(policy_end_idx + offset, l);
            }
        }
        let out = format!("{}\n", lines.join("\n"));
        let tmp = path.with_extension("toml.tmp");
        if std::fs::write(&tmp, out).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }

    /// Count active (non-expired) WeChat iLink sessions currently deployed on this node.
    pub fn count_active_sessions(&self) -> usize {
        let now = Utc::now().timestamp();
        let Ok(rd) = std::fs::read_dir(self.weixin_dir.join("senders")) else {
            return 0;
        };
        let mut count = 0usize;
        for entry in rd.flatten() {
            let p = entry.path().join("session.json");
            if let Ok(raw) = std::fs::read_to_string(&p)
                && let Ok(v) = serde_json::from_str::<WeixinSessionFile>(&raw)
                && v.channel == "weixin"
                && v.expires_at > now
            {
                count += 1;
            }
        }
        count
    }

    fn build_ilink_client(&self) -> Result<reqwest::Client> {
        Ok(reqwest::Client::builder()
            .no_proxy()
            .http1_only()
            .timeout(Duration::from_secs(40))
            .build()?)
    }

    /// Request a fresh dynamic WeChat iLink login QR code on demand.
    pub async fn create_qr(&self) -> Result<(u16, Value)> {
        let active = self.count_active_sessions();
        if self.max_sessions > 0 && active >= self.max_sessions {
            return Ok((
                429,
                json!({
                    "ok": false,
                    "error": format!(
                        "本节点当前在线微信会话已达运营商设定上限（{active}/{}），请扩容新节点或分流至备用节点",
                        self.max_sessions
                    ),
                    "activeSessions": active,
                    "maxSessions": self.max_sessions,
                    "overflowJoinUrl": self.overflow_join_url,
                }),
            ));
        }
        let client = self.build_ilink_client()?;
        let url = format!(
            "{}/ilink/bot/get_bot_qrcode?bot_type={ILINK_BOT_TYPE}",
            self.ilink_api_base
        );
        let resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| anyhow!("请求 iLink 二维码失败: {e}"))?;
        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            bail!("iLink get_bot_qrcode HTTP {st}: {txt}");
        }
        let qr: QrCodeResp = resp.json().await?;
        let svg = render_qr_svg(&qr.qrcode_img_content);
        Ok((
            200,
            json!({
                "ok": true,
                "token": qr.qrcode,
                "qrContent": qr.qrcode_img_content,
                "qrSvg": svg,
                "baseUrl": self.ilink_api_base,
                "activeSessions": active,
                "maxSessions": self.max_sessions,
            }),
        ))
    }

    /// Poll iLink scan status; on `confirmed`, atomically persist `session.json` so
    /// `aginx-channels` `SessionWatcher` hot-loads it within 5 seconds.
    pub async fn poll_status(&self, token: &str, base_override: Option<&str>) -> Result<Value> {
        let token = token.trim();
        if token.is_empty() {
            bail!("token is required");
        }
        // Strict host-only validation for `base_override`: only exact default `ilink_api_base`
        // or pure `https://<host>.weixin.qq.com` (no userinfo, query, fragment, or path tricks!).
        let base = match base_override.map(str::trim).filter(|s| !s.is_empty()) {
            Some(ov) if ov == self.ilink_api_base => ov.trim_end_matches('/').to_string(),
            Some(ov) if is_strict_weixin_https_origin(ov) => ov.trim_end_matches('/').to_string(),
            _ => self.ilink_api_base.clone(),
        };

        let client = self.build_ilink_client()?;
        let url = format!(
            "{base}/ilink/bot/get_qrcode_status?qrcode={}",
            urlencoding::encode(token)
        );
        let resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| anyhow!("轮询 iLink 扫码状态失败: {e}"))?;
        if !resp.status().is_success() {
            let st = resp.status();
            let txt = resp.text().await.unwrap_or_default();
            bail!("iLink get_qrcode_status HTTP {st}: {txt}");
        }
        let body_text = resp.text().await?;
        let st: QrStatusResp = serde_json::from_str(&body_text)
            .map_err(|e| anyhow!("解析 iLink 状态响应失败: {e}: {body_text}"))?;

        match st.status.as_str() {
            "confirmed" => {
                let bot_token = st
                    .bot_token
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| anyhow!("confirmed 但缺少 bot_token"))?;
                let ilink_bot_id = st
                    .ilink_bot_id
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| anyhow!("confirmed 但缺少 ilink_bot_id"))?;
                let baseurl = st.baseurl.unwrap_or_else(|| self.ilink_api_base.clone());
                let raw_uid = st
                    .ilink_user_id
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| ilink_bot_id.clone());
                let slug = sanitize_sender_slug(&raw_uid);
                // Refuse overwriting an existing non-concierge (owner) WeChat session via public `/join`!
                let existing_path = self.weixin_dir.join("senders").join(&slug).join("session.json");
                if let Ok(raw_existing) = std::fs::read_to_string(&existing_path)
                    && let Ok(v) = serde_json::from_str::<Value>(&raw_existing)
                    && v.get("bind_agent").and_then(|x| x.as_str()) != Some("directory_concierge")
                {
                    bail!("该微信号已绑定为机主个人通道，禁止通过导购扫码覆盖");
                }
                let session = WeixinSessionFile {
                    channel: "weixin".into(),
                    sender_key: "openid".into(),
                    bot_id: format!("concierge_{slug}"),
                    bot_token,
                    baseurl,
                    ilink_bot_id,
                    user_id: Some(raw_uid.clone()),
                    expires_at: Utc::now().timestamp() + 86_400,
                    bind_agent: Some("directory_concierge".into()),
                    context_tokens: HashMap::new(),
                };
                write_session_atomic(&self.weixin_dir, &slug, &session)?;
                Ok(json!({
                    "ok": true,
                    "status": "confirmed",
                    "directoryId": self.directory_id,
                    "directoryName": self.directory_name,
                    "message": format!("已接入「{}」AI 导购白泽！请直接回到微信发消息找店下单。", self.directory_name),
                }))
            }
            "scaned_but_redirect" => {
                let redirect_base = st
                    .redirect_host
                    .as_deref()
                    .map(|h| format!("https://{h}"))
                    .unwrap_or_else(|| base.clone());
                Ok(json!({
                    "ok": true,
                    "status": "scaned_but_redirect",
                    "redirectBaseUrl": redirect_base,
                }))
            }
            other => Ok(json!({
                "ok": true,
                "status": other,
            })),
        }
    }

    /// Mobile-friendly self-hosted `/join` page printed as a static QR on posters & table tents.
    pub fn render_join_html(&self) -> String {
        let name = html_escape(&self.directory_name);
        let dir_id = html_escape(&self.directory_id);
        let active = self.count_active_sessions();
        let cap_note = if self.max_sessions > 0 {
            format!("当前节点在线：{active} / {}（黄页方自管）", self.max_sessions)
        } else {
            format!("当前节点在线：{active}（黄页方自托管节点）")
        };
        format!(
            r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no" />
<title>{name} · 微信领用白泽导购</title>
<style>
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{ font-family: -apple-system, BlinkMacSystemFont, "PingFang SC", sans-serif; background: #f6f7f9; color: #191919; padding: 24px 18px; }}
  .card {{ max-width: 420px; margin: 0 auto; background: #fff; border-radius: 20px; padding: 26px 22px; box-shadow: 0 6px 24px rgba(0,0,0,0.06); text-align: center; }}
  .badge {{ display: inline-block; background: #ecfdf5; color: #047857; font-size: 13px; font-weight: 600; padding: 4px 12px; border-radius: 999px; margin-bottom: 12px; }}
  h1 {{ font-size: 22px; font-weight: 700; margin-bottom: 8px; }}
  .sub {{ font-size: 14px; color: #666; line-height: 1.5; margin-bottom: 18px; }}
  .qrbox {{ width: 240px; height: 240px; margin: 0 auto 14px; padding: 10px; border: 1px solid #eceef2; border-radius: 16px; background: #fff; display: flex; align-items: center; justify-content: center; }}
  .qrbox svg {{ width: 100%; height: 100%; display: block; }}
  .status {{ font-size: 15px; font-weight: 600; color: #07c160; min-height: 22px; margin-bottom: 12px; }}
  .status.err {{ color: #dc2626; }}
  .btn {{ display: inline-block; background: #07c160; color: #fff; border: none; border-radius: 12px; padding: 11px 22px; font-size: 15px; font-weight: 600; cursor: pointer; }}
  .meta {{ margin-top: 16px; font-size: 12px; color: #8c8c94; line-height: 1.6; }}
</style>
</head>
<body>
  <div class="card">
    <div class="badge">白泽严选黄页 · 零平台抽成直连</div>
    <h1>{name}</h1>
    <div class="sub">无需下载 App、无需更换手机。长按或微信扫下方专属码，即刻在微信里用本黄页的白泽找好店、问实时菜价、直连商号点单。</div>
    <div class="qrbox" id="qr">正在生成专属接入码...</div>
    <div class="status" id="st">准备中...</div>
    <button class="btn" id="refreshBtn" style="display:none">刷新二维码</button>
    <div class="meta">
      <div>黄页标识：{dir_id}</div>
      <div>{cap_note}</div>
      <div>多用户会话硬隔离 · 仅连根注册局验签商号 · 绝不自动扣款</div>
    </div>
  </div>
<script>
(function () {{
  var qrEl = document.getElementById('qr');
  var stEl = document.getElementById('st');
  var btn = document.getElementById('refreshBtn');
  var activeToken = null;
  var activeBase = null;
  var stopped = false;
  var basePrefix = window.location.pathname.replace(/\/join\/?$/, '');

  async function startQr() {{
    stopped = false;
    btn.style.display = 'none';
    stEl.className = 'status';
    stEl.textContent = '正在向微信 iLink 申请专属二维码...';
    qrEl.textContent = '加载中...';
    try {{
      var r = await fetch(basePrefix + '/api/v1/directory/concierge/qr', {{ method: 'POST' }});
      var d = await r.json();
      if (!r.ok || !d.ok) {{
        stEl.className = 'status err';
        if (d.overflowJoinUrl) {{
          stEl.innerHTML = (d.error || '本节点已满载') + ' <a href="' + d.overflowJoinUrl + '" style="color:#07c160">点击切换备用节点</a>';
        }} else {{
          stEl.textContent = d.error || ('请求失败 HTTP ' + r.status);
        }}
        btn.style.display = 'inline-block';
        return;
      }}
      activeToken = d.token;
      activeBase = d.baseUrl;
      qrEl.innerHTML = d.qrSvg || ('<a href="' + d.qrContent + '">点击打开授权链接</a>');
      stEl.textContent = '请长按或微信扫描上方二维码确认接入';
      pollLoop();
    }} catch (e) {{
      stEl.className = 'status err';
      stEl.textContent = '网络异常，请点击刷新重试';
      btn.style.display = 'inline-block';
    }}
  }}

  async function pollLoop() {{
    while (!stopped && activeToken) {{
      try {{
        var u = basePrefix + '/api/v1/directory/concierge/qr/status?token=' + encodeURIComponent(activeToken);
        if (activeBase) u += '&base=' + encodeURIComponent(activeBase);
        var r = await fetch(u);
        var d = await r.json();
        if (!d.ok) {{
          stEl.className = 'status err';
          stEl.textContent = d.error || '轮询出错';
          btn.style.display = 'inline-block';
          return;
        }}
        if (d.status === 'scaned') {{
          stEl.textContent = '已扫码，请在微信点「确认登录」...';
        }} else if (d.status === 'scaned_but_redirect' && d.redirectBaseUrl) {{
          activeBase = d.redirectBaseUrl;
        }} else if (d.status === 'confirmed') {{
          stEl.textContent = d.message || '接入成功！请回到微信直接发消息。';
          stopped = true;
          return;
        }} else if (d.status === 'expired') {{
          stEl.className = 'status err';
          stEl.textContent = '二维码已过期，请刷新重新扫码';
          btn.style.display = 'inline-block';
          return;
        }}
      }} catch (_) {{}}
      await new Promise(function (res) {{ setTimeout(res, 1500); }});
    }}
  }}

  btn.addEventListener('click', startQr);
  startQr();
}})();
</script>
</body>
</html>"#
        )
    }
}

fn write_session_atomic(weixin_dir: &Path, slug: &str, session: &WeixinSessionFile) -> Result<()> {
    let dir = weixin_dir.join("senders").join(slug);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("session.json");
    let tmp = path.with_extension("json.tmp");
    let raw = serde_json::to_string_pretty(session)?;
    std::fs::write(&tmp, raw)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_svg_and_channel_toml_seed_and_session_counting_work() {
        let tmp = tempfile::tempdir().unwrap();
        let wx_dir = tmp.path().join("weixin");
        let svc = ConciergeJoinService::new(
            "sz-food".into(),
            "深圳美食严选".into(),
            wx_dir.clone(),
            2,
            DEFAULT_ILINK_API_BASE.into(),
        );
        // channel.toml auto-seeded with concierge_mode = true
        let ch_toml = std::fs::read_to_string(wx_dir.join("channel.toml")).unwrap();
        assert!(ch_toml.contains("concierge_mode = true"));
        assert!(ch_toml.contains("max_concierge_sessions = 2"));

        // Inline SVG QR renders cleanly
        let svg = render_qr_svg("https://example.com/join");
        assert!(svg.starts_with("<svg ") && svg.contains("<path d=\"M"));

        // Active session count tracks non-expired sessions only
        assert_eq!(svc.count_active_sessions(), 0);
        let active = WeixinSessionFile {
            channel: "weixin".into(),
            sender_key: "openid".into(),
            bot_id: "b1".into(),
            bot_token: "t1".into(),
            baseurl: DEFAULT_ILINK_API_BASE.into(),
            ilink_bot_id: "bot1@im.bot".into(),
            user_id: Some("u1@im.wechat".into()),
            expires_at: Utc::now().timestamp() + 3600,
            bind_agent: Some("directory_concierge".into()),
            context_tokens: HashMap::new(),
        };
        write_session_atomic(&wx_dir, "u1@im.wechat", &active).unwrap();
        let expired = WeixinSessionFile {
            expires_at: Utc::now().timestamp() - 10,
            ..active
        };
        write_session_atomic(&wx_dir, "u_old@im.wechat", &expired).unwrap();
        assert_eq!(svc.count_active_sessions(), 1);
    }
}
