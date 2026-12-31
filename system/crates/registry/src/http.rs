//! Minimal pure-Rust HTTP/1.1 JSON server over TCP or TLS (zero heavy framework bloat,
//! musl-static friendly, bounded request body, strict non-loopback TLS enforcement).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::{anyhow, bail, Result};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

pub const MAX_HTTP_BODY_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub query: HashMap<String, String>,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn json(status: u16, value: &serde_json::Value) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body: serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec()),
        }
    }

    pub fn html(status: u16, html: String) -> Self {
        Self {
            status,
            content_type: "text/html; charset=utf-8",
            body: html.into_bytes(),
        }
    }

    pub fn ok(value: serde_json::Value) -> Self {
        Self::json(200, &value)
    }

    pub fn err(status: u16, msg: &str) -> Self {
        Self::json(status, &serde_json::json!({ "ok": false, "error": msg }))
    }
}

pub fn load_tls_acceptor(cert_path: &Path, key_path: &Path) -> Result<TlsAcceptor> {
    let cf = std::fs::File::open(cert_path)
        .map_err(|e| anyhow!("open TLS cert {}: {e}", cert_path.display()))?;
    let mut cr = std::io::BufReader::new(cf);
    let certs: Vec<_> = rustls_pemfile::certs(&mut cr)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| anyhow!("parse TLS cert: {e}"))?;
    if certs.is_empty() {
        bail!("no certificates in {}", cert_path.display());
    }
    let kf = std::fs::File::open(key_path)
        .map_err(|e| anyhow!("open TLS key {}: {e}", key_path.display()))?;
    let mut kr = std::io::BufReader::new(kf);
    let key = rustls_pemfile::private_key(&mut kr)
        .map_err(|e| anyhow!("parse TLS key: {e}"))?
        .ok_or_else(|| anyhow!("no private key in {}", key_path.display()))?;
    let cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_no_client_auth()
    .with_single_cert(certs, key)?;
    Ok(TlsAcceptor::from(Arc::new(cfg)))
}

fn status_reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        _ => "Internal Server Error",
    }
}

fn parse_query(qs: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in qs.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let dk = urlencoding::decode(k).unwrap_or_else(|_| k.into()).into_owned();
            let dv = urlencoding::decode(v).unwrap_or_else(|_| v.into()).into_owned();
            if !dk.is_empty() {
                map.insert(dk, dv);
            }
        }
    }
    map
}

async fn read_http_request<R: AsyncRead + Unpin>(reader: &mut BufReader<R>) -> Result<Option<HttpRequest>> {
    let mut req_line = String::new();
    let n = reader.read_line(&mut req_line).await?;
    if n == 0 {
        return Ok(None);
    }
    let parts: Vec<&str> = req_line.trim().split_whitespace().collect();
    if parts.len() < 2 {
        bail!("malformed HTTP request line");
    }
    let method = parts[0].to_ascii_uppercase();
    let raw_target = parts[1];
    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p.to_string(), parse_query(q)),
        None => (raw_target.to_string(), HashMap::new()),
    };

    let mut headers = HashMap::new();
    let mut header_count = 0usize;
    loop {
        let mut line = String::new();
        let m = reader.read_line(&mut line).await?;
        if m == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        header_count += 1;
        if header_count > 64 {
            bail!("too many HTTP headers");
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_len: usize = headers
        .get("content-length")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if content_len > MAX_HTTP_BODY_BYTES {
        bail!("request body exceeds limit");
    }
    let mut body = vec![0u8; content_len];
    if content_len > 0 {
        reader.read_exact(&mut body).await?;
    }

    Ok(Some(HttpRequest {
        method,
        path,
        query,
        headers,
        body,
    }))
}

async fn handle_stream<S, F, Fut>(stream: S, handler: Arc<F>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    F: Fn(HttpRequest) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = HttpResponse> + Send,
{
    let (r, mut w) = tokio::io::split(stream);
    let mut reader = BufReader::new(r);
    let resp = match read_http_request(&mut reader).await {
        Ok(Some(req)) => handler(req).await,
        Ok(None) => return,
        Err(e) => HttpResponse::err(400, &format!("bad request: {e}")),
    };
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        resp.status,
        status_reason(resp.status),
        resp.content_type,
        resp.body.len()
    );
    let _ = w.write_all(head.as_bytes()).await;
    let _ = w.write_all(&resp.body).await;
    let _ = w.flush().await;
}

/// Bind and serve HTTP/HTTPS requests. Non-loopback binds strictly require TLS.
pub async fn serve<F, Fut>(
    listen_addr: &str,
    tls_cert: Option<&Path>,
    tls_key: Option<&Path>,
    handler: F,
) -> Result<()>
where
    F: Fn(HttpRequest) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = HttpResponse> + Send + 'static,
{
    let host_part = listen_addr
        .rsplit_once(':')
        .map(|(h, _)| h)
        .unwrap_or(listen_addr);
    let acceptor = match (tls_cert, tls_key) {
        (Some(c), Some(k)) => Some(load_tls_acceptor(c, k)?),
        (None, None) => {
            if !baize_acp::is_loopback_host(host_part) {
                bail!(
                    "安全拦截：baize-registry 绑定非回环地址 {} 必须配置 --tls-cert 与 --tls-key",
                    listen_addr
                );
            }
            None
        }
        _ => bail!("--tls-cert 和 --tls-key 必须同时提供"),
    };

    let listener = TcpListener::bind(listen_addr).await?;
    tracing::info!(
        "baize-registry listening on {} (TLS: {})",
        listener.local_addr()?,
        acceptor.is_some()
    );
    let handler = Arc::new(handler);

    loop {
        let (stream, peer) = listener.accept().await?;
        let h = handler.clone();
        let acc = acceptor.clone();
        tokio::spawn(async move {
            if let Some(a) = acc {
                match a.accept(stream).await {
                    Ok(tls) => handle_stream(tls, h).await,
                    Err(e) => tracing::warn!("TLS handshake failed from {peer}: {e}"),
                }
            } else {
                handle_stream(stream, h).await;
            }
        });
    }
}

/// Outbound crowdsourced `aginx-relay` HTTP/HTTPS tunnel client (fixes P0-2!):
/// Lets ANY NAT-ed Baize device (e.g. Pixel 5 on 4G / home Wi-Fi) serve `/join`, `/shop/app/*`,
/// and `/api/v1/directory/*` via ANY community `aginx-relay` with ZERO inbound ports!
pub async fn serve_via_relay<F, Fut>(
    relay_addr: &str,
    tls_domain: Option<&str>,
    node_id: &str,
    relay_secret: &str,
    insecure_loopback: bool,
    handler: F,
) -> Result<()>
where
    F: Fn(HttpRequest) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = HttpResponse> + Send + 'static,
{
    let host_part = relay_addr
        .rsplit_once(':')
        .map(|(h, _)| h)
        .unwrap_or(relay_addr);
    let use_tls = !(insecure_loopback && baize_acp::is_loopback_host(host_part));
    if !use_tls && !baize_acp::is_loopback_host(host_part) {
        bail!("安全拦截：连接非回环中继 {relay_addr} 必须启用 TLS");
    }

    let handler = Arc::new(handler);
    loop {
        match run_relay_tunnel_once(
            relay_addr,
            tls_domain.unwrap_or(host_part),
            node_id,
            relay_secret,
            use_tls,
            handler.clone(),
        )
        .await
        {
            Ok(()) => tracing::warn!("relay HTTP tunnel closed, reconnecting in 3s..."),
            Err(e) => tracing::warn!("relay HTTP tunnel error ({e}), reconnecting in 3s..."),
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

async fn run_relay_tunnel_once<F, Fut>(
    relay_addr: &str,
    sni_domain: &str,
    node_id: &str,
    relay_secret: &str,
    use_tls: bool,
    handler: Arc<F>,
) -> Result<()>
where
    F: Fn(HttpRequest) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = HttpResponse> + Send + 'static,
{
    let tcp = tokio::net::TcpStream::connect(relay_addr).await?;
    if use_tls {
        let mut root_store = rustls::RootCertStore::empty();
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()?
        .with_root_certificates(root_store)
        .with_no_client_auth();
        let connector = tokio_rustls::TlsConnector::from(Arc::new(cfg));
        let server_name = rustls::pki_types::ServerName::try_from(sni_domain.to_string())
            .map_err(|_| anyhow!("invalid TLS SNI domain: {sni_domain}"))?;
        let tls = connector.connect(server_name, tcp).await?;
        drive_relay_tunnel_stream(tls, node_id, relay_secret, handler).await
    } else {
        drive_relay_tunnel_stream(tcp, node_id, relay_secret, handler).await
    }
}

async fn drive_relay_tunnel_stream<S, F, Fut>(
    stream: S,
    node_id: &str,
    relay_secret: &str,
    handler: Arc<F>,
) -> Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    F: Fn(HttpRequest) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = HttpResponse> + Send + 'static,
{
    use base64::Engine;

    let (r, w) = tokio::io::split(stream);
    let mut reader = BufReader::new(r);
    let writer = Arc::new(tokio::sync::Mutex::new(w));

    let reg = serde_json::json!({
        "type": "register",
        "id": node_id,
        "key": relay_secret,
        "token": relay_secret,
        "http_tunnel": true,
    });
    {
        let mut wl = writer.lock().await;
        wl.write_all(reg.to_string().as_bytes()).await?;
        wl.write_all(b"\n").await?;
        wl.flush().await?;
    }

    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            return Ok(());
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        match v.get("type").and_then(|x| x.as_str()).unwrap_or("") {
            "registered" => {
                tracing::info!(
                    node = %node_id,
                    url = %v.get("url").and_then(|x| x.as_str()).unwrap_or(""),
                    "connected to crowdsourced relay HTTP/HTTPS tunnel"
                );
            }
            "ping" => {
                let mut wl = writer.lock().await;
                let _ = wl.write_all(b"{\"type\":\"pong\"}\n").await;
                let _ = wl.flush().await;
            }
            "error" => {
                bail!(
                    "relay rejected registration: {}",
                    v.get("message").and_then(|x| x.as_str()).unwrap_or("unknown")
                );
            }
            "http_req" => {
                let req_id = v.get("req_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let method = v.get("method").and_then(|x| x.as_str()).unwrap_or("GET").to_string();
                let raw_target = v.get("target").and_then(|x| x.as_str()).unwrap_or("/").to_string();
                let (path, query) = match raw_target.split_once('?') {
                    Some((p, q)) => (p.to_string(), parse_query(q)),
                    None => (raw_target, HashMap::new()),
                };
                let headers: HashMap<String, String> = v
                    .get("headers")
                    .and_then(|x| serde_json::from_value(x.clone()).ok())
                    .unwrap_or_default();
                let body = v
                    .get("body_b64")
                    .and_then(|x| x.as_str())
                    .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
                    .unwrap_or_default();
                let req = HttpRequest {
                    method,
                    path,
                    query,
                    headers,
                    body,
                };
                let h = handler.clone();
                let wr = writer.clone();
                tokio::spawn(async move {
                    let resp = h(req).await;
                    let resp_frame = serde_json::json!({
                        "type": "http_resp",
                        "req_id": req_id,
                        "status": resp.status,
                        "content_type": resp.content_type,
                        "body_b64": base64::engine::general_purpose::STANDARD.encode(&resp.body),
                    });
                    let mut wl = wr.lock().await;
                    let _ = wl.write_all(resp_frame.to_string().as_bytes()).await;
                    let _ = wl.write_all(b"\n").await;
                    let _ = wl.flush().await;
                });
            }
            _ => {}
        }
    }
}
