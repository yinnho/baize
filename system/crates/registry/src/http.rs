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
