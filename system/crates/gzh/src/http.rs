//! Minimal pure-Rust HTTPS/1.1 client (`rustls` + `webpki-roots`, zero OpenSSL)
//! with per-account SOCKS5h (`socks5h://`) and HTTP CONNECT (`http://`) proxy support
//! and raw UTF-8 JSON + `multipart/form-data` uploads for `api.weixin.qq.com`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const IO_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

fn tls_client_config() -> Arc<ClientConfig> {
    static CFG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    CFG.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let roots = RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let cfg = ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        Arc::new(cfg)
    })
    .clone()
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ProxySpec {
    Socks5(String, u16),
    HttpConnect(String, u16),
}

fn parse_proxy_url(raw: &str) -> Option<ProxySpec> {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("none") || s.eq_ignore_ascii_case("direct") {
        return None;
    }
    let (is_socks, rest) = if let Some(r) = s
        .strip_prefix("socks5h://")
        .or_else(|| s.strip_prefix("socks5://"))
    {
        (true, r)
    } else {
        let r = s
            .strip_prefix("http://")
            .or_else(|| s.strip_prefix("https://"))?;
        (false, r)
    };
    let host_port = rest.split('/').next().unwrap_or(rest);
    let host_port = host_port.rsplit('@').next().unwrap_or(host_port);
    let (h, p_str) = host_port.rsplit_once(':')?;
    let port: u16 = p_str.parse().ok()?;
    let h = h.trim_matches(['[', ']']);
    if h.is_empty() {
        return None;
    }
    if is_socks {
        Some(ProxySpec::Socks5(h.to_string(), port))
    } else {
        Some(ProxySpec::HttpConnect(h.to_string(), port))
    }
}

/// Read the active system proxy URL configured via Settings (`BAIZE_PROXY_URL` / `HTTPS_PROXY` / `ALL_PROXY`).
pub fn read_system_proxy_url() -> String {
    if let Ok(raw) = std::fs::read_to_string("/etc/aginx/env") {
        let mut map = std::collections::BTreeMap::new();
        for line in raw.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let body = t.strip_prefix("export ").unwrap_or(t).trim();
            if let Some((k, v)) = body.split_once('=') {
                let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                if !val.is_empty() {
                    map.insert(k.trim().to_string(), val);
                }
            }
        }
        for k in ["BAIZE_PROXY_URL", "HTTPS_PROXY", "ALL_PROXY", "https_proxy", "all_proxy"] {
            if let Some(v) = map.get(k) {
                return v.clone();
            }
        }
    }
    for k in ["BAIZE_PROXY_URL", "HTTPS_PROXY", "ALL_PROXY", "https_proxy", "all_proxy"] {
        if let Ok(v) = std::env::var(k) {
            let t = v.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    String::new()
}

pub fn validate_proxy_url(raw: &str) -> Result<String> {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("none") || s.eq_ignore_ascii_case("direct") {
        return Ok(String::new());
    }
    if s.eq_ignore_ascii_case("system") {
        return Ok("system".to_string());
    }
    if s.eq_ignore_ascii_case("relay") {
        return Ok("relay".to_string());
    }
    if let Some(domain) = s.strip_prefix("relay://") {
        let host = domain.trim().trim_end_matches('/');
        if host.is_empty()
            || host.len() > 128
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        {
            bail!("无效中继器域名：{s}");
        }
        return Ok(format!("relay://{host}"));
    }
    if parse_proxy_url(s).is_none() {
        bail!("无效代理地址：{s}（支持 direct、system、http://host:port 或 socks5h://host:port）");
    }
    Ok(s.to_string())
}

fn configure_sock(sock: &TcpStream) {
    let _ = sock.set_read_timeout(Some(IO_TIMEOUT));
    let _ = sock.set_write_timeout(Some(IO_TIMEOUT));
    let _ = sock.set_nodelay(true);
}

fn connect_direct(host: &str, port: u16) -> Result<TcpStream> {
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .with_context(|| format!("DNS 解析失败：{host}:{port}"))?
        .collect();
    let mut last_err = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(sock) => {
                configure_sock(&sock);
                return Ok(sock);
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(anyhow!(
        "连接 {host}:{port} 失败：{}",
        last_err.map(|e| e.to_string()).unwrap_or_default()
    ))
}

fn socks5_handshake(stream: &mut TcpStream, host: &str, port: u16) -> Result<()> {
    let hb = host.as_bytes();
    if hb.is_empty() || hb.len() > 255 {
        bail!("SOCKS5 目标主机名非法：{host}");
    }
    stream.write_all(&[0x05, 0x01, 0x00])?;
    stream.flush()?;
    let mut greet = [0u8; 2];
    stream.read_exact(&mut greet)?;
    if greet[0] != 0x05 || greet[1] != 0x00 {
        bail!("SOCKS5 代理握手失败（method={}）", greet[1]);
    }
    let mut req = Vec::with_capacity(7 + hb.len());
    req.extend_from_slice(&[0x05, 0x01, 0x00, 0x03, hb.len() as u8]);
    req.extend_from_slice(hb);
    req.extend_from_slice(&port.to_be_bytes());
    stream.write_all(&req)?;
    stream.flush()?;

    let mut hdr = [0u8; 4];
    stream.read_exact(&mut hdr)?;
    if hdr[0] != 0x05 || hdr[1] != 0x00 {
        bail!("SOCKS5 转发到 {host}:{port} 失败（rep=0x{:02x}）", hdr[1]);
    }
    match hdr[3] {
        0x01 => {
            let mut skip = [0u8; 6];
            stream.read_exact(&mut skip)?;
        }
        0x03 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len)?;
            let mut skip = vec![0u8; len[0] as usize + 2];
            stream.read_exact(&mut skip)?;
        }
        0x04 => {
            let mut skip = [0u8; 18];
            stream.read_exact(&mut skip)?;
        }
        other => bail!("SOCKS5 返回未知地址类型：0x{other:02x}"),
    }
    Ok(())
}

fn http_connect_handshake(stream: &mut TcpStream, host: &str, port: u16) -> Result<()> {
    let req = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n");
    stream.write_all(req.as_bytes())?;
    stream.flush()?;
    let mut buf = Vec::with_capacity(256);
    let mut byte = [0u8; 1];
    while buf.len() < 4096 {
        stream.read_exact(&mut byte)?;
        buf.push(byte[0]);
        if buf.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let resp = String::from_utf8_lossy(&buf);
    let first = resp.lines().next().unwrap_or("");
    if !first.contains(" 200") {
        bail!("HTTP 代理 CONNECT {host}:{port} 失败：{first}");
    }
    Ok(())
}

fn connect_tls(host: &str, port: u16, proxy: &str) -> Result<StreamOwned<ClientConnection, TcpStream>> {
    let sock = if let Some(spec) = parse_proxy_url(proxy) {
        let (ph, pp) = match &spec {
            ProxySpec::Socks5(h, p) | ProxySpec::HttpConnect(h, p) => (h.as_str(), *p),
        };
        let mut s = connect_direct(ph, pp).with_context(|| format!("连接代理 {ph}:{pp} 失败"))?;
        match spec {
            ProxySpec::Socks5(_, _) => socks5_handshake(&mut s, host, port)?,
            ProxySpec::HttpConnect(_, _) => http_connect_handshake(&mut s, host, port)?,
        }
        s
    } else {
        connect_direct(host, port)?
    };
    let server_name = ServerName::try_from(host.to_string())
        .map_err(|_| anyhow!("非法 TLS 主机名：{host}"))?;
    let conn = ClientConnection::new(tls_client_config(), server_name)
        .with_context(|| format!("初始化 TLS 失败：{host}"))?;
    Ok(StreamOwned::new(conn, sock))
}

#[derive(Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn read_http_response<R: Read>(stream: R) -> Result<HttpResponse> {
    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    if reader.read_line(&mut status_line)? == 0 {
        bail!("HTTPS 服务端提前关闭连接");
    }
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow!("无法解析 HTTP 状态行：{}", status_line.trim()))?;

    let mut content_length: Option<usize> = None;
    let mut chunked = false;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vl = v.trim();
            if kl == "content-length" {
                content_length = vl.parse::<usize>().ok();
            } else if kl == "transfer-encoding" && vl.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
        }
    }

    let mut body = Vec::new();
    if chunked {
        loop {
            let mut sz_line = String::new();
            if reader.read_line(&mut sz_line)? == 0 {
                break;
            }
            let hex = sz_line.split(';').next().unwrap_or("").trim();
            let sz = usize::from_str_radix(hex, 16)
                .with_context(|| format!("无效 chunk 长度：{hex}"))?;
            if sz == 0 {
                break;
            }
            if body.len() + sz > MAX_BODY_BYTES {
                bail!("HTTP 响应体超过 16 MB 上限");
            }
            let start = body.len();
            body.resize(start + sz, 0);
            reader.read_exact(&mut body[start..])?;
            let mut crlf = String::new();
            let _ = reader.read_line(&mut crlf);
        }
    } else if let Some(len) = content_length {
        if len > MAX_BODY_BYTES {
            bail!("HTTP 响应体超过 16 MB 上限");
        }
        body.resize(len, 0);
        reader.read_exact(&mut body)?;
    } else {
        let mut limited = reader.take(MAX_BODY_BYTES as u64);
        limited.read_to_end(&mut body)?;
    }

    Ok(HttpResponse { status, body })
}

pub fn https_request_with_headers(
    method: &str,
    host: &str,
    path_and_query: &str,
    content_type: Option<&str>,
    extra_headers: &[(&str, &str)],
    body: &[u8],
    proxy: &str,
) -> Result<HttpResponse> {
    let mut tls = connect_tls(host, 443, proxy)?;
    let mut head = format!(
        "{method} {path_and_query} HTTP/1.1\r\n\
         Host: {host}\r\n\
         User-Agent: baize-gzh/0.1\r\n\
         Accept: application/json, text/plain, */*\r\n\
         Connection: close\r\n"
    );
    for (k, v) in extra_headers {
        let clean_v = v.replace(['\r', '\n'], "");
        head.push_str(&format!("{k}: {clean_v}\r\n"));
    }
    if let Some(ct) = content_type {
        head.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    if !body.is_empty() || method == "POST" {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    tls.write_all(head.as_bytes())?;
    if !body.is_empty() {
        tls.write_all(body)?;
    }
    tls.flush()?;
    read_http_response(tls)
}

pub fn https_request(
    method: &str,
    host: &str,
    path_and_query: &str,
    content_type: Option<&str>,
    body: &[u8],
    proxy: &str,
) -> Result<HttpResponse> {
    https_request_with_headers(method, host, path_and_query, content_type, &[], body, proxy)
}

pub fn https_get(host: &str, path_and_query: &str, proxy: &str) -> Result<HttpResponse> {
    https_request("GET", host, path_and_query, None, &[], proxy)
}

pub fn https_get_with_headers(
    host: &str,
    path_and_query: &str,
    extra_headers: &[(&str, &str)],
    proxy: &str,
) -> Result<HttpResponse> {
    https_request_with_headers("GET", host, path_and_query, None, extra_headers, &[], proxy)
}

/// POST raw UTF-8 JSON bytes (`serde_json::to_vec` keeps Chinese UTF-8 unescaped — critical for
/// WeChat `newspic` drafts which store `\uXXXX` literally if escaped!).
pub fn https_post_json(
    host: &str,
    path_and_query: &str,
    payload: &serde_json::Value,
    proxy: &str,
) -> Result<HttpResponse> {
    https_post_json_with_headers(host, path_and_query, &[], payload, proxy)
}

pub fn https_post_json_with_headers(
    host: &str,
    path_and_query: &str,
    extra_headers: &[(&str, &str)],
    payload: &serde_json::Value,
    proxy: &str,
) -> Result<HttpResponse> {
    let bytes = serde_json::to_vec(payload)?;
    https_request_with_headers(
        "POST",
        host,
        path_and_query,
        Some("application/json; charset=utf-8"),
        extra_headers,
        &bytes,
        proxy,
    )
}

/// POST `multipart/form-data` with a single file field (`field_name`, e.g. `"media"`).
#[allow(clippy::too_many_arguments)]
pub fn https_post_multipart_file_with_headers(
    host: &str,
    path_and_query: &str,
    extra_headers: &[(&str, &str)],
    field_name: &str,
    filename: &str,
    mime_type: &str,
    file_bytes: &[u8],
    proxy: &str,
) -> Result<HttpResponse> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let boundary = format!("----BaizeGzhBoundary{now_ms}");
    let safe_name = filename.replace(['"', '\r', '\n', '\\'], "_");
    let mut body = Vec::with_capacity(file_bytes.len() + 256);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\n\
             Content-Disposition: form-data; name=\"{field_name}\"; filename=\"{safe_name}\"\r\n\
             Content-Type: {mime_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(file_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let ct = format!("multipart/form-data; boundary={boundary}");
    https_request_with_headers(
        "POST",
        host,
        path_and_query,
        Some(&ct),
        extra_headers,
        &body,
        proxy,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn parses_chunked_and_fixed_http_responses_and_validates_proxy() {
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
                        b\r\n{\"ok\":true}\r\n0\r\n\r\n";
        let resp = read_http_response(Cursor::new(chunked.to_vec())).unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(resp.text(), "{\"ok\":true}");

        let fixed = b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n1.2.3.4\r\n!";
        let resp2 = read_http_response(Cursor::new(fixed.to_vec())).unwrap();
        assert_eq!(resp2.text(), "1.2.3.4\r\n!");

        assert_eq!(validate_proxy_url("direct").unwrap(), "");
        assert_eq!(validate_proxy_url("system").unwrap(), "system");
        assert_eq!(validate_proxy_url("relay").unwrap(), "relay");
        assert_eq!(
            validate_proxy_url("relay://relay.aginx.net").unwrap(),
            "relay://relay.aginx.net"
        );
        assert!(validate_proxy_url("relay://bad host!").is_err());
        assert_eq!(
            validate_proxy_url("socks5h://127.0.0.1:8800").unwrap(),
            "socks5h://127.0.0.1:8800"
        );
        assert!(validate_proxy_url("ftp://bad:21").is_err());
    }
}
