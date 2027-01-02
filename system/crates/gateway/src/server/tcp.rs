//! Direct TLS (`agent://`) Server for aginx-gateway (ACP v1.1 §10.1 · mandatory SSL/TLS).

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

use crate::agent::AgentManager;
use crate::config::Config;
use super::handler::Handler;

/// Load PEM certificate chain and private key into a `tokio_rustls::TlsAcceptor`.
pub fn load_tls_acceptor(cert_path: &Path, key_path: &Path) -> anyhow::Result<TlsAcceptor> {
    let cert_file = std::fs::File::open(cert_path)
        .map_err(|e| anyhow::anyhow!("open TLS cert {}: {e}", cert_path.display()))?;
    let mut cert_reader = std::io::BufReader::new(cert_file);
    let certs: Vec<_> = rustls_pemfile::certs(&mut cert_reader)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| anyhow::anyhow!("parse TLS cert {}: {e}", cert_path.display()))?;
    if certs.is_empty() {
        anyhow::bail!("no certificates found in {}", cert_path.display());
    }

    let key_file = std::fs::File::open(key_path)
        .map_err(|e| anyhow::anyhow!("open TLS key {}: {e}", key_path.display()))?;
    let mut key_reader = std::io::BufReader::new(key_file);
    let key = rustls_pemfile::private_key(&mut key_reader)
        .map_err(|e| anyhow::anyhow!("parse TLS key {}: {e}", key_path.display()))?
        .ok_or_else(|| anyhow::anyhow!("no private key found in {}", key_path.display()))?;

    let tls_cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| anyhow::anyhow!("invalid TLS protocol versions: {e}"))?
    .with_no_client_auth()
    .with_single_cert(certs, key)
    .map_err(|e| anyhow::anyhow!("invalid TLS cert/key pair: {e}"))?;
    Ok(TlsAcceptor::from(Arc::new(tls_cfg)))
}

/// aginx Direct TCP / Direct TLS Server
pub struct Server {
    config: Arc<Config>,
    agent_manager: AgentManager,
    conn_semaphore: Arc<Semaphore>,
    tls_acceptor: Option<TlsAcceptor>,
}

impl Server {
    pub fn new(config: Arc<Config>, agent_manager: AgentManager) -> anyhow::Result<Self> {
        let conn_semaphore = Arc::new(Semaphore::new(config.server.max_connections));
        let tls_acceptor = match (&config.server.tls_cert, &config.server.tls_key) {
            (Some(c), Some(k)) => Some(load_tls_acceptor(c, k)?),
            (None, None) => {
                if !baize_acp::is_loopback_host(&config.server.host) {
                    anyhow::bail!(
                        "安全拦截：direct 模式绑定非回环地址 {} 时，agent:// 强制要求配置 server.tls_cert 与 server.tls_key（SSL/TLS）",
                        config.server.host
                    );
                }
                None
            }
            _ => anyhow::bail!("server.tls_cert and server.tls_key must be configured together"),
        };
        Ok(Self {
            config,
            agent_manager,
            conn_semaphore,
            tls_acceptor,
        })
    }

    pub async fn run(self) -> anyhow::Result<()> {
        let addr_str = if self.config.server.host.contains(':') {
            format!("[{}]:{}", self.config.server.host, self.config.server.port)
        } else {
            format!("{}:{}", self.config.server.host, self.config.server.port)
        };
        let addr: SocketAddr = addr_str
            .parse()
            .map_err(|e| anyhow::anyhow!("Invalid address {}: {}", addr_str, e))?;

        let listener = TcpListener::bind(addr).await?;
        tracing::info!(
            "Listening on {} (TLS: {})",
            addr,
            self.tls_acceptor.is_some()
        );

        let shared_handler = Handler::new(self.config.clone(), self.agent_manager.clone());

        loop {
            let (stream, peer_addr) = listener.accept().await?;

            let permit = match self.conn_semaphore.clone().try_acquire_owned() {
                Ok(permit) => permit,
                Err(_) => {
                    tracing::warn!("Connection limit reached, rejecting {}", peer_addr);
                    let error_json = r#"{"jsonrpc":"2.0","error":{"code":-32000,"message":"Connection limit reached"}}"#;
                    let mut s = stream;
                    let _ = s.write_all(error_json.as_bytes()).await;
                    let _ = s.write_all(b"\n").await;
                    continue;
                }
            };

            // Share ONE AcpHandler across all direct TCP/TLS connections so rate limits,
            // issued_cards, and consumed_cards cannot be reset by opening a new socket!
            let handler = shared_handler.clone();
            let tls_acceptor = self.tls_acceptor.clone();

            tokio::spawn(async move {
                if let Some(acceptor) = tls_acceptor {
                    match tokio::time::timeout(
                        std::time::Duration::from_secs(10),
                        acceptor.accept(stream),
                    )
                    .await
                    {
                        Ok(Ok(tls_stream)) => {
                            if let Err(e) = handler.handle(tls_stream, peer_addr).await {
                                tracing::error!("TLS connection error from {}: {}", peer_addr, e);
                            }
                        }
                        Ok(Err(e)) => {
                            tracing::warn!("TLS handshake failed from {}: {}", peer_addr, e);
                        }
                        Err(_) => {
                            tracing::warn!("TLS handshake timed out from {}", peer_addr);
                        }
                    }
                } else if let Err(e) = handler.handle(stream, peer_addr).await {
                    tracing::error!("Connection error from {}: {}", peer_addr, e);
                }
                drop(permit);
            });
        }
    }
}

#[cfg(test)]
mod tls_tests {
    use super::*;

    #[tokio::test]
    async fn direct_tls_accepts_tls_and_rejects_plaintext() {
        let cert = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let cert_p = tmp.path().join("cert.pem");
        let key_p = tmp.path().join("key.pem");
        std::fs::write(&cert_p, cert.cert.pem()).unwrap();
        std::fs::write(&key_p, cert.key_pair.serialize_pem()).unwrap();

        let acceptor = load_tls_acceptor(&cert_p, &key_p).expect("load self-signed cert/key");
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let srv = tokio::spawn(async move {
            let (s, _) = listener.accept().await.unwrap();
            acceptor.accept(s).await
        });

        // Negative test: raw plaintext TCP MUST fail TLS handshake!
        let mut raw = tokio::net::TcpStream::connect(addr).await.unwrap();
        raw.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n")
            .await
            .unwrap();
        drop(raw);
        let res = srv.await.unwrap();
        assert!(res.is_err(), "Direct TLS server must reject plaintext TCP traffic");
    }

    #[test]
    fn direct_mode_non_loopback_without_tls_is_rejected() {
        let mut cfg = Config::default();
        cfg.server.mode = crate::config::ServerMode::Direct;
        cfg.server.host = "0.0.0.0".to_string();
        cfg.server.tls_cert = None;
        cfg.server.tls_key = None;
        let am = AgentManager::from_config(&cfg);
        let err = Server::new(Arc::new(cfg), am).err().expect("non-loopback direct server without TLS must fail");
        assert!(err.to_string().contains("SSL/TLS"));

        // Loopback-only internal IPC (`127.0.0.1`) remains permitted without TLS
        let mut local_cfg = Config::default();
        local_cfg.server.mode = crate::config::ServerMode::Direct;
        local_cfg.server.host = "127.0.0.1".to_string();
        let local_am = AgentManager::from_config(&local_cfg);
        assert!(Server::new(Arc::new(local_cfg), local_am).is_ok());
    }
}
