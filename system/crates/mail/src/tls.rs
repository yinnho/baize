//! Pure-Rust TLS stream helper (`rustls` + `webpki-roots`, zero OpenSSL dependency).

use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
pub const IO_TIMEOUT: Duration = Duration::from_secs(25);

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

pub fn connect_tcp(host: &str, port: u16) -> Result<TcpStream> {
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
                let _ = sock.set_read_timeout(Some(IO_TIMEOUT));
                let _ = sock.set_write_timeout(Some(IO_TIMEOUT));
                let _ = sock.set_nodelay(true);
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

pub fn upgrade_tls(sock: TcpStream, host: &str) -> Result<StreamOwned<ClientConnection, TcpStream>> {
    let server_name = ServerName::try_from(host.to_string())
        .map_err(|_| anyhow!("非法 TLS 主机名：{host}"))?;
    let conn = ClientConnection::new(tls_client_config(), server_name)
        .with_context(|| format!("初始化 TLS 连接失败：{host}"))?;
    Ok(StreamOwned::new(conn, sock))
}

pub fn connect_tls(host: &str, port: u16) -> Result<StreamOwned<ClientConnection, TcpStream>> {
    let sock = connect_tcp(host, port)?;
    upgrade_tls(sock, host)
}
