//! aginx-relay - Relay Server for aginx
//!
//! 中继服务器，让内网的 aginx 可以对外提供服务
//!
//! 协议:
//! 1. aginx 注册: {"type":"register"} -> {"type":"registered","id":"xxx","url":"agent://xxx.relay.aginx.net"}
//! 2. 客户端连接: {"type":"connect","target":"xxx"} -> {"type":"connected"} 或 {"type":"error","message":"..."}
//! 3. JSON-RPC 消息: 客户端发送纯 JSON-RPC，Relay 内部路由时包装，返回时解包
//!
//! 使用纯 TCP 长连接，不是 WebSocket

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// 明文/TLS 双腿类型擦除（安全面刀C：内建 TLS accept）
trait AsyncStream: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> AsyncStream for T {}

/// 擦除后的连接腿：TCP 与 TLS 同走 Box<dyn AsyncStream>，split 后归一成这两种
type RelayReader = BufReader<Box<dyn tokio::io::AsyncRead + Unpin + Send>>;
type RelayWriter = Arc<tokio::sync::Mutex<Box<dyn tokio::io::AsyncWrite + Unpin + Send>>>;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, RwLock};

/// aginx-relay - Relay Server
#[derive(Parser, Debug)]
#[command(name = "aginx-relay")]
#[command(version, about, long_about = None)]
struct Args {
    /// 监听端口 (aginx 连接)
    #[arg(short = 'p', long, default_value = "8600")]
    port: u16,

    /// 可选：众包 HTTP/HTTPS 反向隧道监听端口（0 = 关闭；开启后任何 NAT 后的白泽机可免公网 IP 暴露 /join、/shop/app/* 与黄页查询）
    #[arg(long, default_value = "0")]
    http_port: u16,

    /// 监听地址
    #[arg(short = 'H', long, default_value = "0.0.0.0")]
    host: String,

    /// Relay 域名 (用于生成 URL)
    #[arg(long, default_value = "relay.aginx.net")]
    domain: String,

    /// 启用调试日志
    #[arg(short = 'd', long)]
    debug: bool,

    /// 旧共享密钥——仅迁移窗放行（安全面刀A：全员轮换后退役）
    #[arg(long, alias = "secret")]
    legacy_secret: Option<String>,

    /// 设备注册表（id -> key_hash）。存在即启用认领制：未注册 id 一律拒
    #[arg(long)]
    devices: Option<PathBuf>,

    /// 客户端注册表（token_hash -> principal）。agc register 领 token 后入册
    #[arg(long)]
    clients: Option<PathBuf>,

    /// 数据目录（配对码/锁定账）。默认 /var/lib/aginx-relay
    #[arg(long, default_value = "/var/lib/aginx-relay")]
    data_dir: PathBuf,

    /// TLS 证书/私钥（PEM）。给了就内建 TLS accept
    #[arg(long)]
    tls_cert: Option<PathBuf>,

    #[arg(long)]
    tls_key: Option<PathBuf>,

    /// 明知故犯：非回环明文监听（只许本地联调用）
    #[arg(long)]
    allow_plaintext: bool,

    #[command(subcommand)]
    command: Option<AdminCommand>,
}

/// 管理子命令：注册表的铸码/盘点/吊销（VPS 上跑，产出一次性凭证）
#[derive(Debug, Subcommand)]
enum AdminCommand {
    /// 铸设备凭证：打印 id+key 一次性（operator 写进设备 config）
    PairDevice {
        #[arg(long)]
        id: String,
    },
    /// 铸 agc 客户端配对码：6 位、5 分钟 TTL；agc register 持码领 token
    PairClient {
        #[arg(long)]
        name: String,
        #[arg(long)]
        principal: String,
    },
    /// 盘点注册表
    List,
    /// 吊销（kind=device|client）
    Revoke {
        #[arg(long)]
        kind: String,
        #[arg(long)]
        id: String,
    },
}

/// 连接消息
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type")]
enum RelayMessage {
    /// 心跳
    #[serde(rename = "ping")]
    Ping,

    /// 心跳响应
    #[serde(rename = "pong")]
    Pong,

    /// 注册请求 (aginx -> relay)
    #[serde(rename = "register")]
    Register {
        id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        fingerprint: Option<String>,
    },

    /// 注册成功 (relay -> aginx)
    #[serde(rename = "registered")]
    Registered { id: String, url: String },

    /// 连接请求 (client -> relay)
    #[serde(rename = "connect")]
    Connect { target: String },

    /// 连接成功 (relay -> client)
    #[serde(rename = "connected")]
    Connected { target: String },

    /// 断开通知
    #[serde(rename = "disconnected")]
    Disconnected { client_id: String },

    /// 错误
    #[serde(rename = "error")]
    Error { message: String },

    /// 数据消息 (包含 clientId 的 JSON-RPC)
    #[serde(rename = "data")]
    Data {
        client_id: String,
        /// 服务器断言的客户端身份（clients 注册表 principal）
        #[serde(default, skip_serializing_if = "Option::is_none")]
        principal: Option<String>,
        data: serde_json::Value,
    },

    /// 众包 HTTP/HTTPS 反向隧道请求帧 (relay -> NAT 后的白泽机)
    #[serde(rename = "http_req")]
    HttpReq {
        req_id: String,
        method: String,
        target: String,
        headers: HashMap<String, String>,
        body_b64: String,
    },
}

#[derive(Debug, Clone)]
struct HttpTunnelResp {
    status: u16,
    content_type: String,
    body_b64: String,
}

/// 转发给 aginx 的消息
#[derive(Debug, Clone)]
enum ToAginx {
    Data { client_id: String, principal: Option<String>, data: serde_json::Value },
    /// 客户端断开通知（ACP.md §1.4）：网关据此取消该客户端在飞轮
    Disconnected { client_id: String },
    /// HTTP/HTTPS 反向隧道请求
    HttpReq {
        req_id: String,
        method: String,
        target: String,
        headers: HashMap<String, String>,
        body_b64: String,
    },
}

/// Relay 服务器状态
struct RelayState {
    /// aginx 连接: aginx_id -> sender
    aginx_senders: HashMap<String, mpsc::Sender<ToAginx>>,
    /// 单调连接代号：防止同 aginx_id 重连时旧连接退出误删新连接的路由表
    aginx_conn_ids: HashMap<String, u64>,
    /// 客户端关联: client_id -> (aginx_id, sender)
    client_senders: HashMap<String, (String, mpsc::Sender<String>)>,
    /// aginx 的客户端列表: aginx_id -> Vec<client_id>
    aginx_clients: HashMap<String, Vec<String>>,
    /// 硬件指纹 -> aginx_id 映射 (用于恢复 ID)
    fingerprint_to_id: HashMap<String, String>,
    /// 声明为「公开商号」的设备 ID 集合：允许陌生白泽手机免中继 token 连入，
    /// 由中继按来源 IP 限流，具体业务鉴权交由商户侧 aginx-gateway 的 ac- token 把关。
    public_merchants: std::collections::HashSet<String>,
    /// 公开商号免 token 连入的每 IP 滑动窗口（60s 最多 30 次）
    public_connect_rate: HashMap<String, Vec<i64>>,
    /// 声明启用 HTTP/HTTPS 反向隧道的白泽节点集合（用于 /join、/shop/app/* 与公开黄页）
    http_tunnels: std::collections::HashSet<String>,
    /// 在途 HTTP 隧道请求回执表：req_id -> oneshot responder
    http_pending: HashMap<String, tokio::sync::oneshot::Sender<HttpTunnelResp>>,
}

impl RelayState {
    fn new() -> Self {
        Self {
            aginx_senders: HashMap::new(),
            aginx_conn_ids: HashMap::new(),
            client_senders: HashMap::new(),
            aginx_clients: HashMap::new(),
            fingerprint_to_id: HashMap::new(),
            public_merchants: std::collections::HashSet::new(),
            public_connect_rate: HashMap::new(),
            http_tunnels: std::collections::HashSet::new(),
            http_pending: HashMap::new(),
        }
    }

    fn check_public_connect_rate(&mut self, ip: &str, now_secs: i64) -> bool {
        let cutoff = now_secs - 60;
        let bucket = self.public_connect_rate.entry(ip.to_string()).or_default();
        bucket.retain(|&ts| ts >= cutoff);
        if bucket.len() >= 30 {
            return false;
        }
        bucket.push(now_secs);
        true
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    init_logging(args.debug);

    let paths = Arc::new(RegistryPaths {
        devices: args.devices.clone().unwrap_or_else(|| args.data_dir.join("devices.json")),
        clients: args.clients.clone().unwrap_or_else(|| args.data_dir.join("clients.json")),
        data_dir: args.data_dir.clone(),
    });
    std::fs::create_dir_all(&paths.data_dir)?;

    // 管理子命令：铸码/盘点/吊销（不监听）
    if let Some(cmd) = args.command {
        return run_admin(cmd, &paths, &args.domain);
    }

    // ── fail-closed 三门（安全面刀A/C）──
    // ① 认证材料必须存在：注册表（认领制正路）或迁移窗旧密钥
    if !paths.devices.exists() && !paths.clients.exists() && args.legacy_secret.is_none() {
        anyhow::bail!(
            "no auth material: run 'aginx-relay pair-device/pair-client' to enroll, \
             or pass --legacy-secret during the migration window"
        );
    }
    // ② TLS 配对完整
    if args.tls_cert.is_some() != args.tls_key.is_some() {
        anyhow::bail!("--tls-cert and --tls-key must be provided together");
    }
    // ③ 非回环明文必须显式放行（生产=TLS 或 stunnel 前置+回环绑定）
    let is_loopback = matches!(args.host.as_str(), "127.0.0.1" | "localhost" | "::1");
    let tls_enabled = args.tls_cert.is_some();
    if !tls_enabled && !is_loopback && !args.allow_plaintext {
        anyhow::bail!("refusing plaintext listen on {} without --allow-plaintext", args.host);
    }

    let addr: SocketAddr = format!("{}:{}", args.host, args.port).parse()?;
    let listener = TcpListener::bind(addr).await?;

    // 内建 TLS accept（给了证书就启用）
    let tls_acceptor = if let (Some(cert_path), Some(key_path)) = (&args.tls_cert, &args.tls_key) {
        let certs: Vec<_> = rustls_pemfile::certs(&mut std::io::BufReader::new(std::fs::File::open(cert_path)?))
            .collect::<Result<_, _>>()?;
        let key = rustls_pemfile::private_key(&mut std::io::BufReader::new(std::fs::File::open(key_path)?))?
            .ok_or_else(|| anyhow::anyhow!("no private key found in {}", key_path.display()))?;
        let cfg = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)?;
        Some(tokio_rustls::TlsAcceptor::from(Arc::new(cfg)))
    } else {
        None
    };

    tracing::info!("========================================");
    tracing::info!("aginx-relay v{}", env!("CARGO_PKG_VERSION"));
    tracing::info!("Listening on {} (tls={}, devices={}, clients={})",
        addr, tls_enabled, paths.devices.exists(), paths.clients.exists());
    tracing::info!("Domain: {}", args.domain);
    tracing::info!("========================================");

    let state = Arc::new(RwLock::new(RelayState::new()));
    let domain = Arc::new(args.domain);
    let secret = Arc::new(args.legacy_secret);

    // 可选：启动众包 HTTP/HTTPS 反向隧道入口（解决 NAT 后白泽机 /join 与黄页公网可达性，修复 P0-2！）
    if args.http_port > 0 {
        let http_addr: SocketAddr = format!("{}:{}", args.host, args.http_port).parse()?;
        let http_listener = TcpListener::bind(http_addr).await?;
        tracing::info!(
            "Crowdsourced HTTP/HTTPS tunnel listening on {} (tls={}, route: https://<id>.{}/* or /n/<id>/*)",
            http_addr,
            tls_enabled,
            domain
        );
        let h_state = state.clone();
        let h_domain = domain.clone();
        let h_acc = tls_acceptor.clone();
        tokio::spawn(async move {
            loop {
                let Ok((sock, peer)) = http_listener.accept().await else {
                    continue;
                };
                let st = h_state.clone();
                let dom = h_domain.clone();
                let acc = h_acc.clone();
                tokio::spawn(async move {
                    let stream: Box<dyn AsyncStream> = match acc {
                        Some(a) => match a.accept(sock).await {
                            Ok(s) => Box::new(s),
                            Err(_) => return,
                        },
                        None => Box::new(sock),
                    };
                    handle_http_tunnel_conn(stream, peer, st, dom).await;
                });
            }
        });
    }

    loop {
        let (stream, peer_addr) = listener.accept().await?;
        let state = state.clone();
        let domain = domain.clone();
        let secret = secret.clone();
        let paths = paths.clone();
        let acceptor = tls_acceptor.clone();

        tokio::spawn(async move {
            let stream: Box<dyn AsyncStream> = match acceptor {
                Some(acc) => match acc.accept(stream).await {
                    Ok(s) => Box::new(s),
                    Err(e) => {
                        tracing::warn!("TLS handshake failed from {}: {}", peer_addr, e);
                        return;
                    }
                },
                None => Box::new(stream),
            };
            if let Err(e) = handle_connection(stream, peer_addr, state, domain, secret, paths).await {
                tracing::error!("Connection error from {}: {}", peer_addr, e);
            }
        });
    }
}

async fn handle_connection(
    stream: Box<dyn AsyncStream>,
    peer_addr: SocketAddr,
    state: Arc<RwLock<RelayState>>,
    domain: Arc<String>,
    secret: Arc<Option<String>>,
    paths: Arc<RegistryPaths>,
) -> anyhow::Result<()> {
    let (r, w) = tokio::io::split(stream);
    let mut reader: RelayReader = BufReader::new(Box::new(r));
    let writer: RelayWriter = Arc::new(tokio::sync::Mutex::new(Box::new(w)));

    // 读取第一条消息来确定连接类型（红队 #538 首帧洞：take 封顶 4MB+1，
    // 与主循环 454/580 同闸——首帧无闸=开 N 连接灌 GB 首行内存 DoS）
    let mut first_line = String::new();
    let bytes = (&mut reader).take(MAX_RELAY_LINE as u64 + 1).read_line(&mut first_line).await?;
    if bytes == 0 {
        tracing::debug!("No initial message from {}", peer_addr);
        return Ok(());
    }
    if first_line.len() > MAX_RELAY_LINE {
        tracing::warn!("Oversized first line ({}B) from {}, dropping", first_line.len(), peer_addr);
        send_error(&writer, "line too long").await;
        return Ok(());
    }

    let first_line = first_line.trim();
    let json: serde_json::Value = match serde_json::from_str(first_line) {
        Ok(j) => j,
        Err(e) => {
            tracing::error!("Invalid JSON from {}: {}", peer_addr, e);
            send_error(&writer, &format!("Invalid JSON: {}", e)).await;
            return Ok(());
        }
    };

    let msg_type = json.get("type").and_then(|v| v.as_str()).unwrap_or("");

    match msg_type {
        // 刀A：agc 注册仪式——6 位配对码换 per-client token（principal 注册时声明）
        "registerClient" => {
            handle_register_client(&writer, paths, json).await
        }
        "register" => {
            // 设备注册：认领制（devices 注册表 key 对表），旧共享密钥仅迁移窗
            let requested_id = json.get("id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let provided_key = json.get("key").and_then(|v| v.as_str());
            let provided_legacy = json.get("token").and_then(|v| v.as_str());
            match auth_device_register(&paths, requested_id.as_deref(), provided_key, provided_legacy, &secret) {
                Ok(_) => {}
                Err(reason) => {
                    tracing::warn!("Register rejected from {}: {}", peer_addr, reason);
                    send_error(&writer, &reason).await;
                    return Ok(());
                }
            }
            // 提取硬件指纹 (可选) 与公开商号标志 (可选)
            let fingerprint = json.get("fingerprint").and_then(|v| v.as_str()).map(|s| s.to_string());
            let public_merchant = json
                .get("public_merchant")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let http_tunnel = json
                .get("http_tunnel")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            handle_aginx(reader, writer, state, domain, peer_addr, requested_id, fingerprint, public_merchant, http_tunnel).await
        }
        "connect" => {
            let target = json.get("target").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if target.is_empty() {
                send_error(&writer, "Missing target").await;
                return Ok(());
            }
            // 客户端连接：clients 注册表 token 对表 → 断言 principal；
            // 若目标设备已显式注册为公开商号（public_merchant=true），允许陌生白泽手机
            // 在每 IP 限流下以 principal=None 透传到商户网关，由商户网关自己的 ac- token 把关。
            let principal = match auth_client_connect(&paths, json.get("token").and_then(|v| v.as_str()), &secret) {
                Ok(p) => p,
                Err(reason) => {
                    let mut st = state.write().await;
                    let is_public = st.public_merchants.contains(&target);
                    if is_public {
                        let ip = peer_addr.ip().to_string();
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs() as i64)
                            .unwrap_or(0);
                        if !st.check_public_connect_rate(&ip, now) {
                            drop(st);
                            tracing::warn!("Public merchant connect rate-limited from {} -> [{}]", peer_addr, target);
                            send_error(&writer, "Too many requests to merchant relay; try again shortly").await;
                            return Ok(());
                        }
                        drop(st);
                        tracing::info!("Public merchant anonymous relay connect to [{}] from {}", target, peer_addr);
                        None
                    } else {
                        drop(st);
                        tracing::warn!("Connect rejected from {}: {}", peer_addr, reason);
                        send_error(&writer, &reason).await;
                        return Ok(());
                    }
                }
            };
            tracing::info!("Client to [{}] principal={:?} from {}", target, principal, peer_addr);
            handle_client(reader, writer, state, target, peer_addr, principal).await
        }
        "ping" => {
            // 简单心跳响应
            send_json(&writer, &serde_json::json!({"type": "pong"})).await
        }
        _ => {
            send_error(&writer, &format!("Unknown message type: {}. First message must be 'register' or 'connect'", msg_type)).await;
            Ok(())
        }
    }
}

async fn handle_aginx(
    mut reader: RelayReader,
    writer: RelayWriter,
    state: Arc<RwLock<RelayState>>,
    domain: Arc<String>,
    peer_addr: SocketAddr,
    requested_id: Option<String>,
    fingerprint: Option<String>,
    public_merchant: bool,
    http_tunnel: bool,
) -> anyhow::Result<()> {
    // 确定使用哪个 ID
    let aginx_id = if let Some(id) = requested_id {
        // 验证 ID 格式 (只允许字母数字、短横线、下划线)
        if id.is_empty() || !id.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
            send_error(&writer, "ID must be alphanumeric, '-' or '_'").await;
            return Ok(());
        }
        id
    } else if let Some(ref fp) = fingerprint {
        // 没有指定 ID，但有指纹，尝试根据指纹恢复 ID
        let state_read = state.read().await;
        if let Some(existing_id) = state_read.fingerprint_to_id.get(fp) {
            let existing_id = existing_id.clone();
            tracing::info!("根据指纹恢复 ID: {} -> {}", fp, existing_id);
            existing_id
        } else {
            // 没有找到映射，生成新 ID
            generate_id()
        }
    } else {
        // 自动生成 ID
        generate_id()
    };

    let url = format!("agent://{}.{}", aginx_id, domain);

    tracing::info!("Aginx [{}] registered from {} (fingerprint: {:?})", aginx_id, peer_addr, fingerprint.as_ref().map(|_| "***"));

    // 创建接收通道 + 单调连接代号
    static NEXT_CONN_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let conn_id = NEXT_CONN_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (tx, mut rx) = mpsc::channel::<ToAginx>(100);

    // 注册到状态：如果 ID 已存在，踢掉旧连接（允许重连）
    {
        let mut state = state.write().await;
        if state.aginx_senders.contains_key(&aginx_id) {
            tracing::info!("Aginx [{}] 重连，踢掉旧连接", aginx_id);
            // 关闭旧 sender，让旧的 recv 循环退出
            if let Some(old_tx) = state.aginx_senders.remove(&aginx_id) {
                drop(old_tx);
            }
        }
        state.aginx_senders.insert(aginx_id.clone(), tx);
        state.aginx_conn_ids.insert(aginx_id.clone(), conn_id);
        state.aginx_clients.insert(aginx_id.clone(), Vec::new());
        if public_merchant {
            state.public_merchants.insert(aginx_id.clone());
        } else {
            state.public_merchants.remove(&aginx_id);
        }
        if http_tunnel {
            state.http_tunnels.insert(aginx_id.clone());
        } else {
            state.http_tunnels.remove(&aginx_id);
        }

        // 存储指纹映射
        if let Some(fp) = fingerprint {
            state.fingerprint_to_id.insert(fp, aginx_id.clone());
        }
    }

    // 发送注册成功
    send_msg(&writer, RelayMessage::Registered {
        id: aginx_id.clone(),
        url: url.clone(),
    }).await?;

    let aginx_id_for_recv = aginx_id.clone();
    let state_for_recv = state.clone();
    let writer_for_send = writer.clone();

    // 发送任务: 从通道接收消息并发送给 aginx
    let send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            let out = match msg {
                ToAginx::Data { client_id, principal, data } => RelayMessage::Data { client_id, principal, data },
                ToAginx::Disconnected { client_id } => RelayMessage::Disconnected { client_id },
                ToAginx::HttpReq { req_id, method, target, headers, body_b64 } => {
                    RelayMessage::HttpReq { req_id, method, target, headers, body_b64 }
                }
            };
            if send_msg(&writer_for_send, out).await.is_err() {
                break;
            }
        }
    });

    // 接收任务: 从 aginx 接收消息
    let recv_task = tokio::spawn(async move {
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line).await {
                Ok(0) => break,
                Ok(_) => {
                    if line.len() > MAX_RELAY_LINE {
                        tracing::warn!("Oversized line from aginx [{}], dropping", aginx_id_for_recv);
                        break;
                    }
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }

                    // 解析响应，根据 clientId 转发给对应客户端
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(line) {
                        // 心跳响应
                        if json.get("type").and_then(|v| v.as_str()) == Some("pong") {
                            continue;
                        }
                        // HTTP 反向隧道回执帧
                        if json.get("type").and_then(|v| v.as_str()) == Some("http_resp") {
                            if let Some(req_id) = json.get("req_id").and_then(|v| v.as_str()) {
                                let status = json.get("status").and_then(|v| v.as_u64()).unwrap_or(502) as u16;
                                let content_type = json
                                    .get("content_type")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("application/json; charset=utf-8")
                                    .to_string();
                                let body_b64 = json
                                    .get("body_b64")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let mut st = state_for_recv.write().await;
                                if let Some(resp_tx) = st.http_pending.remove(req_id) {
                                    let _ = resp_tx.send(HttpTunnelResp {
                                        status,
                                        content_type,
                                        body_b64,
                                    });
                                }
                            }
                            continue;
                        }

                        if let Some(client_id) = json.get("clientId").and_then(|v| v.as_str()) {
                            let state = state_for_recv.read().await;
                            if let Some((_, tx)) = state.client_senders.get(client_id) {
                                // 剥离 clientId，发送纯 JSON-RPC 响应给客户端
                                let mut pure_response = json.clone();
                                if let Some(obj) = pure_response.as_object_mut() {
                                    obj.remove("clientId");
                                }
                                if let Ok(s) = serde_json::to_string(&pure_response) {
                                    let _ = tx.send(s).await;
                                }
                            }
                        } else {
                            // Fail-closed: NEVER broadcast unaddressed gateway frames across unrelated clients!
                            tracing::warn!(
                                aginx_id = %aginx_id_for_recv,
                                "dropped gateway frame missing clientId (broadcast disabled for tenant isolation)"
                            );
                        }
                    }
                }
                Err(_) => break,
            }
        }
    });

    // 等待任一任务结束
    tokio::select! {
        _ = send_task => {}
        _ = recv_task => {}
    }

    // 清理（仅当 conn_id 仍为当前活跃连接时清理，防止重连竞态误删新连接）
    cleanup_aginx(&state, &aginx_id, conn_id).await;
    tracing::info!("Aginx [{}] disconnected (conn_id={})", aginx_id, conn_id);

    Ok(())
}

/// Crowdsourced HTTP/HTTPS reverse-tunnel listener for NAT-ed Baize Seed Operators & Directories.
/// Routes EITHER `Host: <node_id>.<domain>` OR path prefix `/n/<node_id>/<rest>` cleanly down
/// the node's outbound relay tunnel (zero inbound ports on the Baize device!).
async fn handle_http_tunnel_conn(
    stream: Box<dyn AsyncStream>,
    peer_addr: SocketAddr,
    state: Arc<RwLock<RelayState>>,
    domain: Arc<String>,
) {
    use base64::Engine;
    let (r, mut w) = tokio::io::split(stream);
    let mut reader = BufReader::new(r);

    let mut req_line = String::new();
    if reader.read_line(&mut req_line).await.unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = req_line.trim().split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0].to_ascii_uppercase();
    let raw_target = parts[1].to_string();

    let mut headers = HashMap::new();
    let mut content_len = 0usize;
    for _ in 0..64 {
        let mut hl = String::new();
        if reader.read_line(&mut hl).await.unwrap_or(0) == 0 {
            break;
        }
        let t = hl.trim();
        if t.is_empty() {
            break;
        }
        if let Some((k, v)) = t.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vv = v.trim().to_string();
            if kl == "content-length" {
                content_len = vv.parse().unwrap_or(0);
            }
            headers.insert(kl, vv);
        }
    }
    if content_len > 2 * 1024 * 1024 {
        let _ = w.write_all(b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        return;
    }
    let mut body = vec![0u8; content_len];
    if content_len > 0 && reader.read_exact(&mut body).await.is_err() {
        return;
    }

    // Resolve target node_id: (1) path prefix `/n/<id>/...` (single-cert VPS friendly!) or (2) Host `<id>.<domain>`
    let (node_id, fwd_target) = if let Some(rest) = raw_target.strip_prefix("/n/") {
        match rest.find('/') {
            Some(idx) => (rest[..idx].to_string(), rest[idx..].to_string()),
            None => (rest.to_string(), "/".to_string()),
        }
    } else if let Some(host) = headers.get("host") {
        let host_no_port = host.split(':').next().unwrap_or(host);
        let suffix = format!(".{}", domain.as_str());
        if let Some(prefix) = host_no_port.strip_suffix(&suffix) {
            (prefix.to_string(), raw_target)
        } else {
            (String::new(), raw_target)
        }
    } else {
        (String::new(), raw_target)
    };

    if node_id.is_empty() || !node_id.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
        let msg = b"{\"ok\":false,\"error\":\"missing target node (use https://<id>.<domain>/... or /n/<id>/...)\"}";
        let head = format!("HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", msg.len());
        let _ = w.write_all(head.as_bytes()).await;
        let _ = w.write_all(msg).await;
        return;
    }

    let req_id = format!("h_{}_{}", rand::random::<u64>(), peer_addr.port());
    let (resp_tx, resp_rx) = tokio::sync::oneshot::channel();
    let sender = {
        let mut st = state.write().await;
        if !st.http_tunnels.contains(&node_id) {
            None
        } else if let Some(tx) = st.aginx_senders.get(&node_id).cloned() {
            st.http_pending.insert(req_id.clone(), resp_tx);
            Some(tx)
        } else {
            None
        }
    };

    let Some(aginx_tx) = sender else {
        let msg = format!("{{\"ok\":false,\"error\":\"node '{node_id}' is offline or HTTP tunnel disabled\"}}");
        let head = format!("HTTP/1.1 502 Bad Gateway\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", msg.len());
        let _ = w.write_all(head.as_bytes()).await;
        let _ = w.write_all(msg.as_bytes()).await;
        return;
    };

    headers.insert("x-forwarded-for".into(), peer_addr.ip().to_string());
    let body_b64 = base64::engine::general_purpose::STANDARD.encode(&body);
    if aginx_tx
        .send(ToAginx::HttpReq {
            req_id: req_id.clone(),
            method,
            target: fwd_target,
            headers,
            body_b64,
        })
        .await
        .is_err()
    {
        state.write().await.http_pending.remove(&req_id);
        let _ = w.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        return;
    }

    match tokio::time::timeout(std::time::Duration::from_secs(30), resp_rx).await {
        Ok(Ok(resp)) => {
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(&resp.body_b64)
                .unwrap_or_default();
            let reason = match resp.status {
                200 => "OK",
                400 => "Bad Request",
                401 => "Unauthorized",
                403 => "Forbidden",
                404 => "Not Found",
                429 => "Too Many Requests",
                _ => "OK",
            };
            // Sanitize content_type against CR/LF HTTP response splitting
            let safe_ct: String = resp
                .content_type
                .chars()
                .filter(|c| !c.is_control())
                .take(128)
                .collect();
            let ct = if safe_ct.trim().is_empty() {
                "application/octet-stream"
            } else {
                safe_ct.as_str()
            };
            let head = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                resp.status,
                reason,
                ct,
                decoded.len()
            );
            let _ = w.write_all(head.as_bytes()).await;
            let _ = w.write_all(&decoded).await;
            let _ = w.flush().await;
        }
        _ => {
            state.write().await.http_pending.remove(&req_id);
            let msg = b"{\"ok\":false,\"error\":\"tunnel upstream timeout\"}";
            let head = format!("HTTP/1.1 504 Gateway Timeout\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", msg.len());
            let _ = w.write_all(head.as_bytes()).await;
            let _ = w.write_all(msg).await;
        }
    }
}

async fn handle_client(
    mut reader: RelayReader,
    writer: RelayWriter,
    state: Arc<RwLock<RelayState>>,
    target_aginx: String,
    peer_addr: SocketAddr,
    // 刀A：clients 注册表断言的 principal（None=旧共享密钥腿，设备侧回落 "relay"）
    client_principal: Option<String>,
) -> anyhow::Result<()> {
    // 检查目标 aginx 是否在线
    let aginx_tx = {
        let state = state.read().await;
        match state.aginx_senders.get(&target_aginx) {
            Some(tx) => tx.clone(),
            None => {
                send_error(&writer, &format!("Aginx [{}] not found", target_aginx)).await;
                return Ok(());
            }
        }
    };

    // 生成客户端 ID
    let client_id = format!("c_{}", generate_id());

    // 纯探活连接（连上即断、零数据）只记 debug，避免 watchdog 周期探测刷屏；
    // 真会话在断开时统一记一条带转发数的 INFO。
    tracing::debug!("Client [{}] connecting to Aginx [{}] from {}", client_id, target_aginx, peer_addr);

    // 发送连接成功
    send_msg(&writer, RelayMessage::Connected { target: target_aginx.clone() }).await?;

    // 创建接收通道
    let (tx, mut rx) = mpsc::channel::<String>(100);

    // 注册客户端
    {
        let mut state = state.write().await;
        state.client_senders.insert(client_id.clone(), (target_aginx.clone(), tx));
        if let Some(clients) = state.aginx_clients.get_mut(&target_aginx) {
            clients.push(client_id.clone());
        }
    }

    let client_id_for_recv = client_id.clone();
    // recv_task 持一份克隆转发数据；原 sender 留给收尾的断连通知。
    let aginx_tx_for_recv = aginx_tx.clone();
    let client_principal_for_recv = client_principal.clone();
    let writer_for_send = writer.clone();

    // 发送任务
    let send_task = tokio::spawn(async move {
        while let Some(text) = rx.recv().await {
            let json: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::json!(&text));
            if send_json(&writer_for_send, &json).await.is_err() {
                break;
            }
        }
    });

    // 接收任务
    let msgs_forwarded = Arc::new(AtomicU64::new(0));
    let msgs_counter = msgs_forwarded.clone();
    let recv_task = tokio::spawn(async move {
        let aginx_tx = aginx_tx_for_recv;
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line).await {
                Ok(0) => break,
                Ok(_) => {
                    if line.len() > MAX_RELAY_LINE {
                        tracing::warn!("Oversized line from client [{}], dropping", client_id_for_recv);
                        break;
                    }
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    msgs_counter.fetch_add(1, Ordering::Relaxed);
                    // 转发给 aginx
                    let json = serde_json::from_str(line).unwrap_or_else(|_| serde_json::json!(&line));
                    let _ = aginx_tx.send(ToAginx::Data {
                        client_id: client_id_for_recv.clone(),
                        principal: client_principal_for_recv.clone(),
                        data: json,
                    }).await;
                }
                Err(_) => break,
            }
        }
    });

    // 等待任一任务结束
    tokio::select! {
        _ = send_task => {}
        _ = recv_task => {}
    }

    // 清理
    cleanup_client(&state, &client_id, &target_aginx).await;
    // 断连通知（ACP.md §1.4）：网关据此取消该客户端在飞轮并杀子进程。
    // aginx 已不在线时 send 失败，忽略即可。
    let _ = aginx_tx
        .send(ToAginx::Disconnected { client_id: client_id.clone() })
        .await;
    let forwarded = msgs_forwarded.load(Ordering::Relaxed);
    if forwarded > 0 {
        tracing::info!("Client [{}] disconnected from Aginx [{}] ({} msgs)", client_id, target_aginx, forwarded);
    } else {
        tracing::debug!("Client [{}] disconnected from Aginx [{}] (probe, no data)", client_id, target_aginx);
    }

    Ok(())
}

async fn cleanup_aginx(state: &Arc<RwLock<RelayState>>, aginx_id: &str, conn_id: u64) {
    let mut state = state.write().await;
    if state.aginx_conn_ids.get(aginx_id).copied() != Some(conn_id) {
        return;
    }
    state.aginx_conn_ids.remove(aginx_id);
    state.aginx_senders.remove(aginx_id);
    state.public_merchants.remove(aginx_id);
    state.http_tunnels.remove(aginx_id);

    // 获取并清理关联的客户端
    // 不变量：client_senders 的 map 条目是该客户端 mpsc::Sender 的唯一持有者
    // （handle_client 不克隆）。摘掉条目 = drop sender = 客户端 send_task 的
    // rx.recv() 返回 None = 连接关闭——aginx（手机网关）掉线时其全部客户端
    // 立即断开、在飞轮立即报「连接已关闭」，不悬死到客户端 idle 超时。
    // 若未来在 handle_client 克隆 tx，此保证静默失效。
    if let Some(clients) = state.aginx_clients.remove(aginx_id) {
        for client_id in clients {
            state.client_senders.remove(&client_id);
        }
    }

    // 清理指纹映射
    state.fingerprint_to_id.retain(|_, id| id != aginx_id);
}

async fn cleanup_client(state: &Arc<RwLock<RelayState>>, client_id: &str, aginx_id: &str) {
    let mut state = state.write().await;
    state.client_senders.remove(client_id);
    if let Some(clients) = state.aginx_clients.get_mut(aginx_id) {
        clients.retain(|id| id != client_id);
    }
}

async fn send_msg(writer: &RelayWriter, msg: RelayMessage,
) -> anyhow::Result<()> {
    let json = serde_json::to_value(msg)?;
    send_json(writer, &json).await
}

async fn send_json(writer: &RelayWriter, value: &serde_json::Value,
) -> anyhow::Result<()> {
    let text = serde_json::to_string(value)?;
    let mut w = writer.lock().await;
    w.write_all(format!("{}\n", text).as_bytes()).await?;
    w.flush().await?;
    Ok(())
}

async fn send_error(writer: &RelayWriter, message: &str,
) {
    let _ = send_msg(writer, RelayMessage::Error { message: message.to_string() }).await;
}

fn generate_id() -> String {
    use rand::Rng;
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    (0..8).map(|_| CHARSET[rng.gen_range(0..CHARSET.len())] as char).collect()
}

fn init_logging(debug: bool) {
    tracing_subscriber::fmt()
        .with_max_level(if debug { tracing::Level::DEBUG } else { tracing::Level::INFO })
        .with_target(false)
        .compact()
        .init();
}

/// Constant-time comparison to prevent timing attacks
fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut result = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        result |= x ^ y;
    }
    result == 0
}

// ============ 安全面刀A（2026-10-25）：注册表 + 配对仪式 ============
// 认领制：devices.json（id→key_hash）/ clients.json（token_hash→principal）
// 都由 admin 子命令铸造；旧共享密钥仅迁移窗（--legacy-secret）放行。
// id 抢占由此死：未注册 id 直接拒，踢旧只发生在凭对 key 重连。

const PAIR_TTL_SECS: i64 = 300;
const MAX_PAIR_ATTEMPTS: u32 = 5;
const LOCKOUT_SECS: i64 = 900;
const MAX_RELAY_LINE: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct DeviceEntry {
    id: String,
    key_hash: String,
    created_at: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct ClientEntry {
    id: String,
    name: String,
    principal: String,
    token_hash: String,
    created_at: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
struct PairCode {
    code: String,
    name: String,
    principal: String,
    created_at: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
struct LockoutState {
    count: u32,
    last_failure: i64,
}

#[derive(Debug, Clone)]
struct RegistryPaths {
    devices: std::path::PathBuf,
    clients: std::path::PathBuf,
    data_dir: std::path::PathBuf,
}

fn sha256_hex(input: &str) -> String {
    use sha2::Digest;
    let d = sha2::Sha256::digest(input.as_bytes());
    d.iter().map(|b| format!("{:02x}", b)).collect()
}

fn random_token() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    (0..32).map(|_| format!("{:02x}", rng.gen::<u8>())).collect()
}

fn random_code() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    (0..6).map(|_| char::from(b'0' + rng.gen_range(0..10))).collect()
}

fn load_json_or_default<T: Default + serde::de::DeserializeOwned>(
    path: &std::path::Path,
) -> T {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_json_0600<T: serde::Serialize>(path: &std::path::Path, v: &T) -> anyhow::Result<()> {
    let body = serde_json::to_string_pretty(v)?;
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(body.as_bytes())?;
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, body)?;
    }
    Ok(())
}

/// 设备注册鉴权（认领制）：devices 表 sha256(key) 对表；表不在=迁移窗
/// 旧密钥；都不满足=拒。
fn auth_device_register(
    paths: &RegistryPaths,
    requested_id: Option<&str>,
    key: Option<&str>,
    legacy_token: Option<&str>,
    legacy_secret: &Arc<Option<String>>,
) -> Result<(), String> {
    if paths.devices.exists() {
        let devices: Vec<DeviceEntry> = load_json_or_default(&paths.devices);
        let id = requested_id.ok_or_else(|| "registration requires an enrolled id".to_string())?;
        let entry = devices.iter().find(|d| d.id == id).ok_or_else(|| {
            format!("device '{}' is not enrolled; ask the operator to run 'aginx-relay pair-device'", id)
        })?;
        let provided = key.ok_or_else(|| "missing device key".to_string())?;
        if !constant_time_eq(&sha256_hex(provided), &entry.key_hash) {
            return Err("invalid device key".to_string());
        }
        return Ok(());
    }
    if let Some(expected) = legacy_secret.as_ref() {
        match legacy_token {
            Some(t) if constant_time_eq(t, expected) => return Ok(()),
            _ => return Err("invalid or missing legacy token".to_string()),
        }
    }
    Err("relay has no auth material configured".to_string())
}

/// 客户端连接鉴权：clients 表 token 对表 → 断言 principal；表不在=
/// 迁移窗旧密钥 → Ok(None)（设备侧回落 principal "relay"）。
fn auth_client_connect(
    paths: &RegistryPaths,
    token: Option<&str>,
    legacy_secret: &Arc<Option<String>>,
) -> Result<Option<String>, String> {
    if paths.clients.exists() {
        let clients: Vec<ClientEntry> = load_json_or_default(&paths.clients);
        let t = token.ok_or_else(|| "missing client token (get one via 'agc register')".to_string())?;
        let th = sha256_hex(t);
        let entry = clients
            .iter()
            .find(|c| constant_time_eq(&th, &c.token_hash))
            .ok_or_else(|| "invalid client token".to_string())?;
        return Ok(Some(entry.principal.clone()));
    }
    if let Some(expected) = legacy_secret.as_ref() {
        match token {
            Some(t) if constant_time_eq(t, expected) => return Ok(None),
            _ => return Err("invalid or missing legacy token".to_string()),
        }
    }
    Err("relay has no auth material configured".to_string())
}

/// registerClient 仪式：6 位码（5min TTL、一次性、5 错锁 15min）换 token
async fn handle_register_client(
    writer: &RelayWriter,
    paths: Arc<RegistryPaths>,
    json: serde_json::Value,
) -> anyhow::Result<()> {
    let lock_path = paths.data_dir.join("lockout.json");
    let pair_path = paths.data_dir.join("pair_codes.json");
    let mut lock: LockoutState = load_json_or_default(&lock_path);
    let now = chrono::Utc::now().timestamp();
    if lock.count >= MAX_PAIR_ATTEMPTS && now - lock.last_failure < LOCKOUT_SECS {
        send_error(writer, "Too many failed attempts; locked out").await;
        return Ok(());
    }
    let code = json.get("code").and_then(|v| v.as_str()).unwrap_or("");
    let pairs: Vec<PairCode> = load_json_or_default(&pair_path);
    let matched = pairs
        .iter()
        .find(|pc| constant_time_eq(pc.code.as_str(), code) && now - pc.created_at <= PAIR_TTL_SECS)
        .cloned();
    match matched {
        None => {
            lock.count += 1;
            lock.last_failure = now;
            let _ = save_json_0600(&lock_path, &lock);
            send_error(writer, "Invalid or expired pair code").await;
        }
        Some(pc) => {
            // 一次性：消费即除 + 清锁定账
            let pairs: Vec<PairCode> = pairs.into_iter().filter(|x| x.code != pc.code).collect();
            save_json_0600(&pair_path, &pairs)?;
            lock = LockoutState::default();
            let _ = save_json_0600(&lock_path, &lock);
            let token = random_token();
            let mut clients: Vec<ClientEntry> = load_json_or_default(&paths.clients);
            clients.push(ClientEntry {
                id: generate_id(),
                name: pc.name.clone(),
                principal: pc.principal.clone(),
                token_hash: sha256_hex(&token),
                created_at: now,
            });
            save_json_0600(&paths.clients, &clients)?;
            tracing::info!("Client [{}] enrolled, principal={}", pc.name, pc.principal);
            send_json(
                writer,
                &serde_json::json!({
                    "type": "registeredClient",
                    "token": token,
                    "name": pc.name,
                    "principal": pc.principal,
                }),
            )
            .await?;
        }
    }
    Ok(())
}

/// 管理子命令：铸设备凭证 / 铸客户端配对码 / 盘点 / 吊销
fn run_admin(cmd: AdminCommand, paths: &RegistryPaths, domain: &str) -> anyhow::Result<()> {
    match cmd {
        AdminCommand::PairDevice { id } => {
            let mut devices: Vec<DeviceEntry> = load_json_or_default(&paths.devices);
            if devices.iter().any(|d| d.id == id) {
                anyhow::bail!("device '{}' already enrolled (revoke first to rotate)", id);
            }
            let key = random_token();
            devices.push(DeviceEntry {
                id: id.clone(),
                key_hash: sha256_hex(&key),
                created_at: chrono::Utc::now().timestamp(),
            });
            save_json_0600(&paths.devices, &devices)?;
            println!("device enrolled: id={}  url=agent://{}.{}", id, id, domain);
            println!("write into device config:  [relay] device_secret = \"<KEY>\"");
            println!("(key shown once)  {}", key);
        }
        AdminCommand::PairClient { name, principal } => {
            let pair_path = paths.data_dir.join("pair_codes.json");
            let mut pairs: Vec<PairCode> = load_json_or_default(&pair_path);
            let code = random_code();
            pairs.push(PairCode {
                code: code.clone(),
                name,
                principal,
                created_at: chrono::Utc::now().timestamp(),
            });
            save_json_0600(&pair_path, &pairs)?;
            println!("pair code (5min TTL, one-shot): {}", code);
            println!("run on the client:  agc register --code {}", code);
        }
        AdminCommand::List => {
            let devices: Vec<DeviceEntry> = load_json_or_default(&paths.devices);
            let clients: Vec<ClientEntry> = load_json_or_default(&paths.clients);
            println!("devices ({}):", devices.len());
            for d in &devices {
                println!("  {}  enrolled={}", d.id, d.created_at);
            }
            println!("clients ({}):", clients.len());
            for c in &clients {
                println!("  {}  principal={}  created={}", c.name, c.principal, c.created_at);
            }
        }
        AdminCommand::Revoke { kind, id } => match kind.as_str() {
            "device" => {
                let mut ds: Vec<DeviceEntry> = load_json_or_default(&paths.devices);
                let before = ds.len();
                ds.retain(|d| d.id != id);
                save_json_0600(&paths.devices, &ds)?;
                println!("removed {} device(s) (was {})", before - ds.len(), before);
            }
            "client" => {
                let mut cs: Vec<ClientEntry> = load_json_or_default(&paths.clients);
                let before = cs.len();
                cs.retain(|c| c.id != id && c.name != id);
                save_json_0600(&paths.clients, &cs)?;
                println!("removed {} client(s) (was {})", before - cs.len(), before);
            }
            _ => anyhow::bail!("kind must be 'device' or 'client'"),
        },
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths_in_tmp() -> (tempfile::TempDir, RegistryPaths) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        let paths = RegistryPaths {
            devices: dir.path().join("devices.json"),
            clients: dir.path().join("clients.json"),
            data_dir: dir.path().join("data"),
        };
        (dir, paths)
    }

    /// 认领制：devices 表 sha256(key) 对表；表不在=迁移窗旧密钥；都不满足=拒。
    #[test]
    fn device_registry_claim_model() {
        let (_d, paths) = paths_in_tmp();
        let secret = Arc::new(Some("legacy-shared".to_string()));

        // 迁移窗：表不在，legacy token 对 → 放行
        assert!(auth_device_register(&paths, Some("redfin"), None, Some("legacy-shared"), &secret).is_ok());
        // 迁移窗：token 错 → 拒
        assert!(auth_device_register(&paths, Some("redfin"), None, Some("wrong"), &secret).is_err());
        // 迁移窗：没带 token → 拒
        assert!(auth_device_register(&paths, Some("redfin"), None, None, &secret).is_err());

        // 表在：认领制生效
        save_json_0600(
            &paths.devices,
            &vec![DeviceEntry { id: "redfin".into(), key_hash: sha256_hex("device-key-1"), created_at: 0 }],
        )
        .unwrap();
        // 未注册 id → 拒（即使 legacy token 对也不能绕）
        assert!(auth_device_register(&paths, Some("panther-x2"), None, Some("legacy-shared"), &secret).is_err());
        // 注册了但 key 错 → 拒（legacy token 对也不能绕）
        assert!(auth_device_register(&paths, Some("redfin"), Some("nope"), Some("legacy-shared"), &secret).is_err());
        // 无 key → 拒
        assert!(auth_device_register(&paths, Some("redfin"), None, Some("legacy-shared"), &secret).is_err());
        // key 对 → 过
        assert!(auth_device_register(&paths, Some("redfin"), Some("device-key-1"), None, &secret).is_ok());
    }

    /// 无任何认证材料 = fail-closed（不是放行成 relay）。
    #[test]
    fn no_auth_material_fail_closed() {
        let (_d, paths) = paths_in_tmp();
        let none = Arc::new(None::<String>);
        assert!(auth_device_register(&paths, Some("redfin"), None, Some("anything"), &none).is_err());
        assert!(auth_client_connect(&paths, Some("anything"), &none).is_err());
    }

    /// clients 表：token 对表 → 断言 principal；表在即全权在表（legacy 不再放行）。
    #[test]
    fn client_registry_asserts_principal() {
        let (_d, paths) = paths_in_tmp();
        let secret = Arc::new(Some("legacy-shared".to_string()));

        // 迁移窗：表不在，legacy token 对 → Ok(None)（设备侧回落 "relay"）
        assert_eq!(auth_client_connect(&paths, Some("legacy-shared"), &secret), Ok(None));
        // 迁移窗：token 错 → 拒
        assert!(auth_client_connect(&paths, Some("wrong"), &secret).is_err());

        // 表在：token 对表 → Some(注册时声明的 principal)
        save_json_0600(
            &paths.clients,
            &vec![ClientEntry {
                id: "c1".into(),
                name: "mac".into(),
                principal: "owner".into(),
                token_hash: sha256_hex("tok-1"),
                created_at: 0,
            }],
        )
        .unwrap();
        assert_eq!(
            auth_client_connect(&paths, Some("tok-1"), &secret),
            Ok(Some("owner".to_string()))
        );
        // 表在：legacy token 即使对也拒（旧共享密钥不再是后门）
        assert!(auth_client_connect(&paths, Some("legacy-shared"), &secret).is_err());
        // 无 token → 拒
        assert!(auth_client_connect(&paths, None, &secret).is_err());
    }

    /// 红队 #538 首帧洞回归：首行同样吃 4MB 闸——合法 JSON 前缀 + 超长
    /// 首行必须断拒（修前 read_line 无界缓冲=开 N 连接内存 DoS）。
    #[tokio::test]
    async fn first_frame_oversized_line_dropped() {
        let (_d, paths) = paths_in_tmp();
        let state = Arc::new(RwLock::new(RelayState::new()));
        let (client, server) = tokio::io::duplex(8192);
        {
            let state = state.clone();
            tokio::spawn(async move {
                let _ = handle_connection(
                    Box::new(server),
                    "127.0.0.1:9".parse().unwrap(),
                    state,
                    Arc::new("relay.aginx.net".into()),
                    Arc::new(None),
                    Arc::new(paths),
                )
                .await;
            });
        }
        let mut client = tokio::io::BufWriter::new(client);
        use tokio::io::AsyncWriteExt as _;
        client.write_all(b"{\"type\":\"register\",\"id\":\"").await.unwrap();
        client.flush().await.unwrap();
        // 4MB+ 的正文（无换行）——写端允许被断（服务器侧封顶后收队）
        let chunk = vec![b'A'; 256 * 1024];
        for _ in 0..(MAX_RELAY_LINE / chunk.len() + 4) {
            let _ = client.write_all(&chunk).await;
            let _ = client.flush().await;
        }
        let _ = client.write_all(b"\"}\n").await;
        let _ = client.flush().await;

        let mut client = client.into_inner();
        let mut resp = String::new();
        use tokio::io::AsyncReadExt as _;
        let _ = client.read_to_string(&mut resp).await; // 读到对端收队
        assert!(
            resp.contains("line too long"),
            "expected line-too-long rejection, got: {}",
            resp.chars().take(120).collect::<String>()
        );
    }

    /// 配对码仪式：正码换 token、一次性、5 错锁 15min。
    #[tokio::test]
    async fn pair_code_ceremony_one_shot_and_lockout() {
        let (_d, paths) = paths_in_tmp();
        save_json_0600(
            &paths.data_dir.join("pair_codes.json"),
            &vec![PairCode {
                code: "123456".into(),
                name: "mac".into(),
                principal: "owner".into(),
                created_at: chrono::Utc::now().timestamp(),
            }],
        )
        .unwrap();

        let (probe, server) = tokio::io::duplex(8192);
        let (_r, w) = tokio::io::split(server);
        let writer: RelayWriter = Arc::new(tokio::sync::Mutex::new(Box::new(w)));
        let mut probe = BufReader::new(probe);
        let mut line = String::new();

        // 正码 → registeredClient + token（token 64 hex）
        handle_register_client(&writer, Arc::new(paths.clone()), serde_json::json!({"code": "123456"}))
            .await
            .unwrap();
        line.clear();
        probe.read_line(&mut line).await.unwrap();
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["type"], "registeredClient");
        assert_eq!(v["name"], "mac");
        assert_eq!(v["principal"], "owner");
        assert_eq!(v["token"].as_str().unwrap().len(), 64);
        // token 已入 clients 表（hash 存、明文不落盘）
        let clients: Vec<ClientEntry> = load_json_or_default(&paths.clients);
        assert!(clients.iter().any(|c| c.principal == "owner" && c.token_hash == sha256_hex(v["token"].as_str().unwrap())));

        // 一次性：同码复用 → error
        line.clear();
        handle_register_client(&writer, Arc::new(paths.clone()), serde_json::json!({"code": "123456"}))
            .await
            .unwrap();
        probe.read_line(&mut line).await.unwrap();
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["type"], "error");
        assert!(v["message"].as_str().unwrap().contains("Invalid or expired"));

        // 5 错 → 锁定：第 6 次连码都不核，直接拒
        for i in 0..MAX_PAIR_ATTEMPTS {
            handle_register_client(&writer, Arc::new(paths.clone()), serde_json::json!({"code": "000000"}))
                .await
                .unwrap();
            line.clear();
            probe.read_line(&mut line).await.unwrap();
            if i == 0 {
                let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
                assert_eq!(v["type"], "error");
            }
        }
        // 铸新码 + 正码也会被锁拦
        save_json_0600(
            &paths.data_dir.join("pair_codes.json"),
            &vec![PairCode {
                code: "654321".into(),
                name: "mac2".into(),
                principal: "owner".into(),
                created_at: chrono::Utc::now().timestamp(),
            }],
        )
        .unwrap();
        line.clear();
        handle_register_client(&writer, Arc::new(paths.clone()), serde_json::json!({"code": "654321"}))
            .await
            .unwrap();
        probe.read_line(&mut line).await.unwrap();
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["type"], "error");
        assert!(v["message"].as_str().unwrap().contains("locked out"));
    }

    /// run_admin 铸腿：pair-device 写 hash 不写明文；重复入册拒（轮换须先 revoke）。
    #[test]
    fn admin_pair_device_dedup() {
        let (_d, paths) = paths_in_tmp();
        run_admin(
            AdminCommand::PairDevice { id: "redfin".into() },
            &paths,
            "relay.aginx.net",
        )
        .unwrap();
        let devices: Vec<DeviceEntry> = load_json_or_default(&paths.devices);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].id, "redfin");
        assert_eq!(devices[0].key_hash.len(), 64);
        assert!(run_admin(AdminCommand::PairDevice { id: "redfin".into() }, &paths, "relay.aginx.net").is_err());
    }
}
