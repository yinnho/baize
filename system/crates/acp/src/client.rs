//! Reusable native Rust ACP v1.1 client over `agent://` (mandatory TLS — Direct TLS & Relay TLS).
//!
//! Used directly by Jianmu (`aginx-term`), `aginx-agent` (`jianmu_merchant_call`), and CLI tools
//! without forking external subprocesses.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::types::{AgentCardView, BaizeCard, CardActionReceipt, EventsPollResult};
use crate::url::AgentUrl;

/// Build a strict `rustls::ClientConfig` using standard WebPKI CA roots plus an optional
/// trusted CA PEM file (`extra_ca`, or `BAIZE_ACP_CA_CERT` / `AGC_CA_CERT` env vars).
/// Certificate chain and hostname/IP verification are ALWAYS enforced.
pub fn build_tls_client_config(extra_ca: Option<&Path>) -> Result<Arc<rustls::ClientConfig>> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    let env_ca = std::env::var("BAIZE_ACP_CA_CERT")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("AGC_CA_CERT")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .map(PathBuf::from);
    let ca_path = extra_ca.map(Path::to_path_buf).or(env_ca);
    if let Some(path) = ca_path {
        let f = std::fs::File::open(&path)
            .with_context(|| format!("打开自定义 CA 证书失败: {}", path.display()))?;
        let mut reader = std::io::BufReader::new(f);
        let certs: Vec<_> = rustls_pemfile::certs(&mut reader)
            .collect::<std::result::Result<Vec<_>, _>>()
            .with_context(|| format!("解析 CA PEM 证书失败: {}", path.display()))?;
        let (added, _) = roots.add_parsable_certificates(certs);
        if added == 0 {
            bail!("CA 证书文件中未找到有效证书: {}", path.display());
        }
    }

    let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(Arc::new(cfg))
}

const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct AcpPromptOutput {
    pub text: String,
    pub cards: Vec<BaizeCard>,
    pub session_id: Option<String>,
    pub stop_reason: String,
}

#[derive(Debug, Clone)]
pub struct RequestAccessOutcome {
    pub status: String,
    pub token: Option<String>,
    pub request_id: Option<String>,
    pub client_id: Option<String>,
    pub allowed_agents: Vec<String>,
}

struct AcpConn {
    reader: BufReader<Box<dyn AsyncRead + Unpin + Send>>,
    writer: Box<dyn AsyncWrite + Unpin + Send>,
    next_id: i64,
}

impl AcpConn {
    async fn connect(url: &AgentUrl, timeout: Duration) -> Result<Self> {
        let dial = url.dial_addr();
        let tcp = tokio::time::timeout(timeout, TcpStream::connect(&dial))
            .await
            .map_err(|_| anyhow!("连接 {dial} 超时"))?
            .with_context(|| format!("连接 {dial} 失败"))?;

        let (reader, writer): (
            Box<dyn AsyncRead + Unpin + Send>,
            Box<dyn AsyncWrite + Unpin + Send>,
        ) = if url.use_tls {
            let cfg = build_tls_client_config(url.ca_cert.as_deref())?;
            let connector = TlsConnector::from(cfg);
            let sni = rustls_pki_types::ServerName::try_from(url.tls_domain.clone())
                .map_err(|e| anyhow!("无效 TLS 域名/IP {}: {e}", url.tls_domain))?;
            let tls = tokio::time::timeout(timeout, connector.connect(sni, tcp))
                .await
                .map_err(|_| anyhow!("TLS 握手超时"))?
                .context("TLS 握手失败")?;
            let (r, w) = tokio::io::split(tls);
            (Box::new(r), Box::new(w))
        } else {
            if !url.is_loopback() {
                bail!(
                    "安全拦截：{} 非本机回环地址，agent:// 强制要求 SSL/TLS",
                    url.relay_host
                );
            }
            let (r, w) = tcp.into_split();
            (Box::new(r), Box::new(w))
        };

        let mut conn = Self {
            reader: BufReader::new(reader),
            writer,
            next_id: 1,
        };

        if let Some(ref target) = url.relay_target {
            let mut connect_frame = json!({
                "type": "connect",
                "target": target,
            });
            if let Some(ref tok) = url.relay_token {
                connect_frame["token"] = json!(tok);
            }
            conn.send_value(&connect_frame).await?;
            loop {
                let frame = conn.recv_value(timeout).await?;
                match frame.get("type").and_then(|v| v.as_str()) {
                    Some("ping") => {
                        conn.send_value(&json!({"type": "pong"})).await?;
                    }
                    Some("pong") => continue,
                    Some("connected") => break,
                    Some("error") => {
                        let msg = frame
                            .get("message")
                            .and_then(|v| v.as_str())
                            .unwrap_or("relay connect failed");
                        bail!("Relay 连接失败：{msg}");
                    }
                    other => bail!("Relay 握手收到未知帧：{other:?}"),
                }
            }
        }

        Ok(conn)
    }

    async fn send_value(&mut self, v: &Value) -> Result<()> {
        let mut s = serde_json::to_string(v)?;
        s.push('\n');
        self.writer.write_all(s.as_bytes()).await?;
        self.writer.flush().await?;
        Ok(())
    }

    async fn recv_value(&mut self, timeout: Duration) -> Result<Value> {
        let mut line = String::new();
        let n = tokio::time::timeout(timeout, self.reader.read_line(&mut line))
            .await
            .map_err(|_| anyhow!("等待响应超时"))??;
        if n == 0 {
            bail!("连接已关闭");
        }
        if line.len() > MAX_LINE_BYTES {
            bail!("响应单行超过 4MB 安全上限");
        }
        serde_json::from_str(line.trim()).context("解析 JSON-RPC 帧失败")
    }

    async fn rpc(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        self.send_value(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))
        .await?;

        loop {
            let v = self.recv_value(timeout).await?;
            if v.get("type").and_then(|t| t.as_str()) == Some("ping") {
                self.send_value(&json!({"type": "pong"})).await?;
                continue;
            }
            if v.get("type").and_then(|t| t.as_str()) == Some("pong") {
                continue;
            }
            if let Some(err) = v.get("error") {
                let code = err.get("code").and_then(|c| c.as_i64()).unwrap_or(-32000);
                let msg = err
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("unknown error");
                bail!("ACP 错误 ({code}): {msg}");
            }
            if v.get("id").and_then(|x| x.as_i64()) == Some(id) {
                return Ok(v.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }

    async fn initialize(&mut self, token: Option<&str>, timeout: Duration) -> Result<bool> {
        let mut params = json!({
            "protocolVersion": "0.1.0",
            "clientInfo": { "name": "baize-acp", "version": env!("CARGO_PKG_VERSION") }
        });
        if let Some(tok) = token.map(str::trim).filter(|s| !s.is_empty()) {
            params["_meta"] = json!({ "authToken": tok });
        }
        let res = self.rpc("initialize", params, timeout).await?;
        Ok(res
            .get("authenticated")
            .and_then(|v| v.as_bool())
            .unwrap_or(false))
    }
}

/// Unauthenticated read-only discovery of a merchant or personal agent card (`describeAgent`).
pub async fn describe_agent(url: &AgentUrl, timeout: Duration) -> Result<AgentCardView> {
    let agent = url
        .agent
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("URL 缺少目标 agent 路径段"))?;
    let mut conn = AcpConn::connect(url, timeout).await?;
    let res = conn
        .rpc("describeAgent", json!({ "agent": agent }), timeout)
        .await?;
    serde_json::from_value(res).context("解析 AgentCardView 失败")
}

/// Request scoped access token via `requestAccess` (auto-approved for merchant cards, or pending for consent).
pub async fn request_access(
    url: &AgentUrl,
    client_name: &str,
    timeout: Duration,
) -> Result<RequestAccessOutcome> {
    request_access_with_referrer(url, client_name, None, timeout).await
}

/// Request a scoped visitor/customer `ac-` token with optional first-touch `referrerDirectory`
/// attribution (CPA-only discovery attribution; repeat orders carry zero referral fee).
pub async fn request_access_with_referrer(
    url: &AgentUrl,
    client_name: &str,
    referrer_directory: Option<&str>,
    timeout: Duration,
) -> Result<RequestAccessOutcome> {
    let mut conn = AcpConn::connect(url, timeout).await?;
    let mut params = json!({ "clientName": client_name });
    if let Some(ref a) = url.agent {
        params["agent"] = json!(a);
    }
    if let Some(ref_dir) = referrer_directory.map(str::trim).filter(|s| !s.is_empty()) {
        params["referrerDirectory"] = json!(ref_dir);
    }
    let res = conn.rpc("requestAccess", params, timeout).await?;
    Ok(RequestAccessOutcome {
        status: res
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string(),
        token: res
            .get("token")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        request_id: res
            .get("requestId")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        client_id: res
            .get("clientId")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        allowed_agents: res
            .get("allowedAgents")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// Execute one streaming ACP `prompt` turn, collecting text chunks and structured `BaizeCard`s.
pub async fn prompt_agent(
    url: &AgentUrl,
    token: Option<&str>,
    message: &str,
    conversation: Option<&str>,
    card_action: Option<CardActionReceipt>,
    timeout: Duration,
) -> Result<AcpPromptOutput> {
    prompt_agent_with_guest(url, token, message, conversation, card_action, None, timeout).await
}

/// Execute one streaming ACP `prompt` turn with optional anonymous `guestHash` (used by Seed Operators
/// so merchants can apply per-guest rate limits & unique-customer CPA without exposing guest PII).
pub async fn prompt_agent_with_guest(
    url: &AgentUrl,
    token: Option<&str>,
    message: &str,
    conversation: Option<&str>,
    card_action: Option<CardActionReceipt>,
    guest_hash: Option<&str>,
    timeout: Duration,
) -> Result<AcpPromptOutput> {
    let agent = url
        .agent
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("system");
    let mut conn = AcpConn::connect(url, timeout).await?;
    let _ = conn.initialize(token, timeout).await?;

    let id = conn.next_id;
    conn.next_id += 1;
    let mut params = json!({
        "agent": agent,
        "message": message,
    });
    if let Some(conv) = conversation.map(str::trim).filter(|s| !s.is_empty()) {
        params["conversation"] = json!(conv);
    }
    if let Some(action) = card_action {
        params["cardAction"] = serde_json::to_value(action)?;
    }
    if let Some(gh) = guest_hash.map(str::trim).filter(|s| !s.is_empty()) {
        params["guestHash"] = json!(gh);
    }

    conn.send_value(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "prompt",
        "params": params,
    }))
    .await?;

    let mut text = String::new();
    let mut cards: Vec<BaizeCard> = Vec::new();
    let mut session_id: Option<String> = None;
    let mut stop_reason = "endTurn".to_string();

    loop {
        let v = conn.recv_value(timeout).await?;
        if let Some(t) = v.get("type").and_then(|x| x.as_str()) {
            if t == "ping" {
                conn.send_value(&json!({"type": "pong"})).await?;
                continue;
            }
            if t == "pong" {
                continue;
            }
        }
        if let Some(err) = v.get("error") {
            let code = err.get("code").and_then(|c| c.as_i64()).unwrap_or(-32000);
            let msg = err
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("prompt error");
            bail!("ACP prompt 错误 ({code}): {msg}");
        }
        match v.get("method").and_then(|m| m.as_str()) {
            Some("chunk") => {
                if let Some(p) = v.get("params") {
                    if let Some(t) = p.get("text").and_then(|x| x.as_str()) {
                        text.push_str(t);
                    }
                    if session_id.is_none() {
                        session_id = p
                            .get("sessionId")
                            .and_then(|x| x.as_str())
                            .map(str::to_string);
                    }
                }
            }
            Some("card") => {
                if let Some(p) = v.get("params")
                    && let Ok(card) = serde_json::from_value::<BaizeCard>(p.clone())
                {
                    if !cards.iter().any(|c| c.card_id == card.card_id) {
                        cards.push(card);
                    }
                }
            }
            _ => {
                if let Some(res) = v.get("result") {
                    if res.get("streaming").and_then(|x| x.as_bool()) == Some(true)
                        && res.get("stopReason").is_none()
                    {
                        continue;
                    }
                    if let Some(sr) = res.get("stopReason").and_then(|x| x.as_str()) {
                        stop_reason = sr.to_string();
                    }
                    if let Some(sid) = res.get("sessionId").and_then(|x| x.as_str()) {
                        session_id = Some(sid.to_string());
                    }
                    if text.is_empty()
                        && let Some(r) = res.get("response").and_then(|x| x.as_str())
                    {
                        text.push_str(r);
                    }
                    if let Some(arr) = res.get("cards").and_then(|x| x.as_array()) {
                        for item in arr {
                            if let Ok(card) = serde_json::from_value::<BaizeCard>(item.clone())
                                && !cards.iter().any(|c| c.card_id == card.card_id)
                            {
                                cards.push(card);
                            }
                        }
                    }
                    break;
                }
            }
        }
    }

    Ok(AcpPromptOutput {
        text,
        cards,
        session_id,
        stop_reason,
    })
}

/// P2P-first multi-endpoint dialer: orders endpoints (0-hop direct global IPv6 > direct domain >
/// crowdsourced relay) and transparently falls back if direct IPv6/NAT is unreachable.
/// Returns `(winning_canonical_uri, AcpPromptOutput)`.
pub async fn prompt_agent_multi_endpoint(
    raw_endpoints: &[String],
    token: Option<&str>,
    message: &str,
    conversation: Option<&str>,
    card_action: Option<CardActionReceipt>,
    guest_hash: Option<&str>,
    timeout: Duration,
) -> Result<(String, AcpPromptOutput)> {
    let ordered = crate::url::order_endpoints_p2p_first(raw_endpoints);
    if ordered.is_empty() {
        bail!("未提供任何合法的 agent:// 端点");
    }
    let mut last_err = anyhow!("all endpoints failed");
    for (idx, ep) in ordered.iter().enumerate() {
        // Use tighter per-attempt connect timeout for non-final direct candidates so fallback is snappy
        let attempt_timeout = if idx + 1 < ordered.len() && ep.relay_target.is_none() {
            timeout.min(Duration::from_secs(6))
        } else {
            timeout
        };
        match prompt_agent_with_guest(
            ep,
            token,
            message,
            conversation,
            card_action.clone(),
            guest_hash,
            attempt_timeout,
        )
        .await
        {
            Ok(out) => return Ok((ep.canonical_base(), out)),
            Err(e) => {
                last_err = e;
            }
        }
    }
    Err(last_err)
}

/// Outbound merchant proactive notification poll (`events/poll`, zero inbound ports).
pub async fn poll_events(
    url: &AgentUrl,
    token: Option<&str>,
    cursor: Option<&str>,
    wait_secs: u64,
    timeout: Duration,
) -> Result<EventsPollResult> {
    let agent = url
        .agent
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("URL 缺少目标 agent"))?;
    let mut conn = AcpConn::connect(url, timeout).await?;
    let _ = conn.initialize(token, timeout).await?;
    let mut params = json!({
        "agent": agent,
        "waitSecs": wait_secs.min(30),
    });
    if let Some(c) = cursor.map(str::trim).filter(|s| !s.is_empty()) {
        params["cursor"] = json!(c);
    }
    let res = conn.rpc("events/poll", params, timeout).await?;
    serde_json::from_value(res).context("解析 EventsPollResult 失败")
}

/// Blocking helper for sync host threads (e.g. `aginx-term` RPC workers).
pub fn block_on_acp<F, T>(fut: F) -> Result<T>
where
    F: std::future::Future<Output = Result<T>>,
{
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("create ACP runtime")?;
    rt.block_on(fut)
}
