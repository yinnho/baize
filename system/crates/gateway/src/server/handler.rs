//! Request handler for aginx-gateway Direct TCP / Direct TLS server.
//!
//! JSON-RPC 2.0 over ndjson supporting `initialize`, `describeAgent`, `requestAccess`,
//! `checkAccess`, `bindDevice`, `listAgents`, `sessions/list`, `events/poll`, `ping`, and `prompt`.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, BufWriter};
use tokio::sync::mpsc;

use crate::acp::{AcpRequest, AcpResponse, Handler as AcpHandler};
use crate::agent::AgentManager;
use crate::auth::AuthLevel;
use crate::config::{AccessMode, Config};

/// Read a line with hard upper bound (`take(max_bytes + 1)` so an attacker cannot OOM RAM before length check).
pub async fn read_line_with_limit<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    line: &mut String,
    max_bytes: usize,
) -> std::io::Result<usize> {
    use tokio::io::AsyncReadExt;
    let mut limited = reader.take((max_bytes as u64).saturating_add(1));
    let bytes_read = limited.read_line(line).await?;
    if bytes_read > 0 && line.len() > max_bytes {
        tracing::warn!("Oversized line ({} bytes), dropping connection", line.len());
        return Ok(0);
    }
    Ok(bytes_read)
}

/// Request handler
#[derive(Clone)]
pub struct Handler {
    handler: Arc<AcpHandler>,
    config: Arc<Config>,
}

impl Handler {
    pub fn new(config: Arc<Config>, agent_manager: AgentManager) -> Self {
        let handler = Arc::new(
            AcpHandler::with_access(config.server.access, config.server.auto_approve, agent_manager)
                .with_jwt_secret(config.auth.jwt_secret.clone())
                .with_local_clients(config.local_clients.clone())
                .with_merchant_limits(
                    config.server.auto_approve_agents.clone(),
                    config.server.max_auto_clients,
                    config.server.request_access_rpm_per_ip,
                )
                .with_directory_gate(
                    config.server.blocked_directories.clone(),
                    config.server.recommended_directories.clone(),
                ),
        );
        Self { handler, config }
    }

    /// Handle a TCP or Direct TLS connection.
    pub async fn handle<S>(self, stream: S, peer_addr: SocketAddr) -> anyhow::Result<()>
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        tracing::info!("Connection from {}", peer_addr);
        let peer_ip = peer_addr.ip().to_string();

        let mut auth: Option<AuthLevel> = if matches!(self.config.server.access, AccessMode::Public)
        {
            // public 毯子授权：独立级别，不带 owner 权柄（admin/铸币面拒）
            Some(AuthLevel::PseudoBound)
        } else {
            None
        };

        let (reader, writer) = tokio::io::split(stream);
        let mut reader = BufReader::new(reader);
        let writer = Arc::new(tokio::sync::Mutex::new(BufWriter::new(writer)));
        let mut line = String::new();
        const MAX_LINE_LENGTH: usize = 4 * 1024 * 1024; // 4MB hard frame cap

        loop {
            line.clear();

            let bytes_read = tokio::time::timeout(
                Duration::from_secs(300),
                reader.read_line(&mut line),
            )
            .await
            .unwrap_or_else(|_| {
                tracing::info!("Idle timeout for {}", peer_addr);
                Ok(0)
            })?;

            if bytes_read == 0 {
                break;
            }

            if line.len() > MAX_LINE_LENGTH {
                tracing::warn!("Oversized line from {}, dropping connection", peer_addr);
                break;
            }

            let line = line.trim();
            if line.is_empty() {
                continue;
            }

            tracing::debug!("Received from {}: {} bytes", peer_addr, line.len());

            let request: AcpRequest = match serde_json::from_str(line) {
                Ok(req) => req,
                Err(e) => {
                    let response = AcpResponse::error(None, -32700, &format!("Parse error: {}", e));
                    send_response(&writer, &response).await?;
                    continue;
                }
            };

            let method = request.method.clone();

            if method == "prompt" {
                let handler = self.handler.clone();
                let writer = writer.clone();
                let (tx, rx) = mpsc::channel::<String>(32);

                let auth_clone = auth.clone();
                tokio::spawn(async move {
                    let writer_clone = writer.clone();
                    let notify_task = tokio::spawn(async move {
                        let mut rx = rx;
                        while let Some(notification) = rx.recv().await {
                            let mut w = writer_clone.lock().await;
                            if let Err(e) = w.write_all(notification.as_bytes()).await {
                                tracing::error!("Failed to write notification: {}", e);
                                break;
                            }
                            if w.write_all(b"\n").await.is_err() {
                                break;
                            }
                            if w.flush().await.is_err() {
                                break;
                            }
                        }
                    });

                    let response = handler
                        .handle_prompt(crate::acp::Face::Local, request, tx, auth_clone)
                        .await;

                    if response.result.as_ref().and_then(|r| r.get("streaming")).is_none() {
                        if let Err(e) = send_response(&writer, &response).await {
                            tracing::error!("Failed to send prompt error: {}", e);
                        }
                    }

                    let _ = notify_task.await;
                });
            } else {
                let (response, new_auth) = self
                    .handler
                    .handle_request_with_source(
                        crate::acp::Face::Local,
                        request,
                        auth.clone(),
                        Some(peer_ip.as_str()),
                    )
                    .await;
                if let Some(new_auth_state) = new_auth {
                    auth = Some(new_auth_state);
                }
                send_response(&writer, &response).await?;
            }
        }

        Ok(())
    }
}

async fn send_response<W: AsyncWrite + Unpin>(
    writer: &Arc<tokio::sync::Mutex<BufWriter<W>>>,
    response: &AcpResponse,
) -> anyhow::Result<()> {
    let json = response.to_ndjson()?;
    let mut w = writer.lock().await;
    w.write_all(json.as_bytes()).await?;
    w.write_all(b"\n").await?;
    w.flush().await?;
    Ok(())
}
