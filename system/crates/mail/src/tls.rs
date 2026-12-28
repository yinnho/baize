//! Pure-Rust TLS stream helper (`rustls` + `webpki-roots`, zero OpenSSL dependency)
//! with automatic SOCKS5h (`aginx-proxy` `127.0.0.1:8800`) and HTTP CONNECT proxy support.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
pub const PROXY_PROBE_TIMEOUT: Duration = Duration::from_secs(5);
pub const IO_TIMEOUT: Duration = Duration::from_secs(25);
pub const DEFAULT_AGINX_SOCKS5: &str = "socks5h://127.0.0.1:8800";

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

fn host_matches_suffix(host: &str, suffixes: &[&str]) -> bool {
    let h = host.trim().to_ascii_lowercase();
    suffixes
        .iter()
        .any(|s| h == *s || h.ends_with(&format!(".{s}")))
}

fn is_overseas_mail_host(host: &str) -> bool {
    host_matches_suffix(
        host,
        &[
            "gmail.com",
            "googlemail.com",
            "google.com",
            "outlook.com",
            "office365.com",
            "hotmail.com",
            "live.com",
            "yahoo.com",
            "icloud.com",
            "me.com",
            "proton.me",
            "fastmail.com",
        ],
    )
}

fn is_domestic_mail_host(host: &str) -> bool {
    host_matches_suffix(
        host,
        &[
            "qq.com",
            "163.com",
            "126.com",
            "yeah.net",
            "189.cn",
            "139.com",
            "aliyun.com",
            "feishu.cn",
            "dingtalk.com",
            "sina.com",
            "sohu.com",
        ],
    )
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
    } else if let Some(r) = s
        .strip_prefix("http://")
        .or_else(|| s.strip_prefix("https://"))
    {
        (false, r)
    } else {
        (false, s)
    };
    let host_port = rest.split('/').next().unwrap_or(rest);
    // Strip optional user:pass@ prefix if present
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

/// Validate and normalize a per-account proxy string (`""` / `"direct"` / `"none"` → `""`).
pub fn validate_proxy_url(raw: &str) -> Result<String> {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("none") || s.eq_ignore_ascii_case("direct") {
        return Ok(String::new());
    }
    let has_valid_scheme = s.starts_with("socks5h://")
        || s.starts_with("socks5://")
        || s.starts_with("http://")
        || s.starts_with("https://");
    if !has_valid_scheme || parse_proxy_url(s).is_none() {
        bail!("无效代理地址：{s}（格式须为 socks5h://host:port、http://host:port 或 direct）");
    }
    Ok(s.to_string())
}

fn configured_proxy() -> Option<ProxySpec> {
    for key in [
        "BAIZE_MAIL_PROXY",
        "ALL_PROXY",
        "all_proxy",
        "HTTPS_PROXY",
        "https_proxy",
    ] {
        if let Ok(v) = std::env::var(key) {
            let trimmed = v.trim();
            if trimmed.eq_ignore_ascii_case("none") || trimmed.eq_ignore_ascii_case("direct") {
                return None;
            }
            if let Some(spec) = parse_proxy_url(trimmed) {
                return Some(spec);
            }
        }
    }
    // Auto-detect on-device `aginx-proxy` SOCKS5 listener (`127.0.0.1:8800`)
    if let Ok(addr) = "127.0.0.1:8800".parse::<SocketAddr>()
        && TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
    {
        return parse_proxy_url(DEFAULT_AGINX_SOCKS5);
    }
    None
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
    if addrs.is_empty() {
        return Err(anyhow!("未解析到服务器地址：{host}:{port}"));
    }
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
        "无法连接邮件服务器 {host}:{port}: {}",
        last_err.map(|e| e.to_string()).unwrap_or_default()
    ))
}

fn socks5_handshake<S: Read + Write>(stream: &mut S, host: &str, port: u16) -> Result<()> {
    let hb = host.as_bytes();
    if hb.is_empty() || hb.len() > 255 {
        bail!("SOCKS5 目标主机名长度非法：{host}");
    }
    // RFC 1928 Greeting: VER=5, NMETHODS=1, METHOD=0 (No Auth)
    stream.write_all(&[0x05, 0x01, 0x00])?;
    stream.flush()?;
    let mut greet = [0u8; 2];
    stream.read_exact(&mut greet)?;
    if greet[0] != 0x05 || greet[1] != 0x00 {
        bail!("SOCKS5 代理握手被拒（method={}）", greet[1]);
    }
    // CONNECT request with ATYP=0x03 (remote DNS resolution / socks5h)
    let mut req = Vec::with_capacity(7 + hb.len());
    req.extend_from_slice(&[0x05, 0x01, 0x00, 0x03, hb.len() as u8]);
    req.extend_from_slice(hb);
    req.extend_from_slice(&port.to_be_bytes());
    stream.write_all(&req)?;
    stream.flush()?;

    let mut hdr = [0u8; 4];
    stream.read_exact(&mut hdr)?;
    if hdr[0] != 0x05 || hdr[1] != 0x00 {
        bail!("SOCKS5 连接 {host}:{port} 失败（rep=0x{:02x}）", hdr[1]);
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

fn http_connect_handshake<S: Read + Write>(stream: &mut S, host: &str, port: u16) -> Result<()> {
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

fn connect_via_proxy(spec: &ProxySpec, host: &str, port: u16) -> Result<TcpStream> {
    let (ph, pp) = match spec {
        ProxySpec::Socks5(h, p) | ProxySpec::HttpConnect(h, p) => (h.as_str(), *p),
    };
    let addrs: Vec<_> = (ph, pp)
        .to_socket_addrs()
        .with_context(|| format!("代理地址解析失败：{ph}:{pp}"))?
        .collect();
    let addr = addrs
        .first()
        .ok_or_else(|| anyhow!("代理地址无可用 IP：{ph}:{pp}"))?;
    let mut sock = TcpStream::connect_timeout(addr, PROXY_PROBE_TIMEOUT)
        .with_context(|| format!("连接本机代理 {ph}:{pp} 失败"))?;
    configure_sock(&sock);
    match spec {
        ProxySpec::Socks5(_, _) => socks5_handshake(&mut sock, host, port)?,
        ProxySpec::HttpConnect(_, _) => http_connect_handshake(&mut sock, host, port)?,
    }
    Ok(sock)
}

pub fn connect_tcp(host: &str, port: u16) -> Result<TcpStream> {
    connect_tcp_with_proxy(host, port, "")
}

/// Connect TCP to `(host, port)` honoring explicit per-account proxy binding:
/// - `account_proxy` non-empty (e.g. `socks5h://127.0.0.1:8800` for Gmail): strictly via that proxy.
/// - `account_proxy` empty (e.g. QQ Mail): strictly direct TCP (no proxy).
pub fn connect_tcp_with_proxy(host: &str, port: u16, account_proxy: &str) -> Result<TcpStream> {
    let explicit_env = std::env::var("BAIZE_MAIL_PROXY")
        .ok()
        .and_then(|v| parse_proxy_url(&v));
    if let Some(spec) = explicit_env {
        return connect_via_proxy(&spec, host, port);
    }

    let trimmed = account_proxy.trim();
    if !trimmed.is_empty()
        && !trimmed.eq_ignore_ascii_case("none")
        && !trimmed.eq_ignore_ascii_case("direct")
    {
        let spec = parse_proxy_url(trimmed)
            .ok_or_else(|| anyhow!("账号代理配置无效：{trimmed}"))?;
        return connect_via_proxy(&spec, host, port);
    }

    // Explicit direct mode when account_proxy is empty: never proxy domestic hosts.
    if is_domestic_mail_host(host) {
        return connect_direct(host, port);
    }

    // For legacy accounts without `proxy` field set yet: keep direct first; if overseas host
    // fails direct and local `aginx-proxy` is listening, do not break backwards compatibility.
    match connect_direct(host, port) {
        Ok(sock) => Ok(sock),
        Err(direct_err) => {
            if is_overseas_mail_host(host)
                && let Some(spec) = configured_proxy()
                && let Ok(sock) = connect_via_proxy(&spec, host, port)
            {
                return Ok(sock);
            }
            Err(direct_err)
        }
    }
}

pub fn upgrade_tls(sock: TcpStream, host: &str) -> Result<StreamOwned<ClientConnection, TcpStream>> {
    let server_name = ServerName::try_from(host.to_string())
        .map_err(|_| anyhow!("非法 TLS 主机名：{host}"))?;
    let conn = ClientConnection::new(tls_client_config(), server_name)
        .with_context(|| format!("初始化 TLS 连接失败：{host}"))?;
    Ok(StreamOwned::new(conn, sock))
}

pub fn connect_tls(host: &str, port: u16) -> Result<StreamOwned<ClientConnection, TcpStream>> {
    connect_tls_with_proxy(host, port, "")
}

pub fn connect_tls_with_proxy(
    host: &str,
    port: u16,
    account_proxy: &str,
) -> Result<StreamOwned<ClientConnection, TcpStream>> {
    let sock = connect_tcp_with_proxy(host, port, account_proxy)?;
    upgrade_tls(sock, host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct MockStream {
        read: Cursor<Vec<u8>>,
        written: Vec<u8>,
    }
    impl Read for MockStream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.read.read(buf)
        }
    }
    impl Write for MockStream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn socks5_http_proxy_handshakes_and_host_classification() {
        assert!(is_overseas_mail_host("imap.gmail.com"));
        assert!(is_overseas_mail_host("smtp.office365.com"));
        assert!(!is_overseas_mail_host("imap.qq.com"));
        assert!(is_domestic_mail_host("smtp.qq.com"));
        assert_eq!(
            parse_proxy_url("socks5h://127.0.0.1:8800"),
            Some(ProxySpec::Socks5("127.0.0.1".into(), 8800))
        );
        assert_eq!(
            parse_proxy_url("http://127.0.0.1:8118"),
            Some(ProxySpec::HttpConnect("127.0.0.1".into(), 8118))
        );
        assert_eq!(parse_proxy_url("direct"), None);
        assert_eq!(validate_proxy_url("direct").unwrap(), "");
        assert_eq!(
            validate_proxy_url("socks5h://127.0.0.1:8800").unwrap(),
            "socks5h://127.0.0.1:8800"
        );
        assert!(validate_proxy_url("ftp://127.0.0.1:8800").is_err());
        assert!(validate_proxy_url("not-a-proxy").is_err());

        // Positive SOCKS5h handshake
        let mut s = MockStream {
            read: Cursor::new(vec![
                0x05, 0x00, // greeting accepted
                0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0, // CONNECT OK
            ]),
            written: Vec::new(),
        };
        socks5_handshake(&mut s, "imap.gmail.com", 993).unwrap();
        assert_eq!(&s.written[0..3], &[0x05, 0x01, 0x00]);
        assert_eq!(&s.written[3..7], &[0x05, 0x01, 0x00, 0x03]);

        // Negative SOCKS5 failure code
        let mut bad = MockStream {
            read: Cursor::new(vec![0x05, 0x00, 0x05, 0x05, 0x00, 0x01]),
            written: Vec::new(),
        };
        assert!(socks5_handshake(&mut bad, "imap.gmail.com", 993).is_err());

        // Positive HTTP CONNECT
        let mut h = MockStream {
            read: Cursor::new(b"HTTP/1.1 200 Connection established\r\n\r\n".to_vec()),
            written: Vec::new(),
        };
        http_connect_handshake(&mut h, "smtp.gmail.com", 465).unwrap();
        assert!(String::from_utf8_lossy(&h.written).starts_with("CONNECT smtp.gmail.com:465"));
    }
}
