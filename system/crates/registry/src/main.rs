//! `baize-registry` CLI — Single binary running either:
//! - `baize-registry root`: Baize Root Merchant Registry (Ed25519 attestation issuer + push to directories)
//! - `baize-registry directory`: Curated Alexa/DMOZ Directory (curator review & ranking, strictly root-verified)

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, Subcommand};
use serde::Deserialize;

use baize_registry::directory::{CurateRequest, DirectorySearchParams, DirectoryService};
use baize_registry::http::{self, HttpRequest, HttpResponse};
use baize_registry::root::{
    push_attestation_to_subscribers, push_heartbeat_to_subscribers, DirectorySubscriber,
    RegisterMerchantRequest, RootService,
};

#[derive(Parser)]
#[command(
    name = "baize-registry",
    version,
    about = "Baize 商号根注册局 & 多 Alexa 策展黄页中心"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 启动商号根注册局（Ed25519 签发不可伪造注册凭证 + 推送各黄页中心收录）
    Root {
        #[arg(long, default_value = "127.0.0.1:8700")]
        listen: String,
        #[arg(long, default_value = "/var/lib/baize-registry-root")]
        data_dir: PathBuf,
        #[arg(long)]
        tls_cert: Option<PathBuf>,
        #[arg(long)]
        tls_key: Option<PathBuf>,
        /// 仅限本地离线联调：跳过向商号 agent:// 发起的反向 TLS 活体 describeAgent 校验
        #[arg(long)]
        skip_live_probe: bool,
    },
    /// 启动策展黄页中心（多 Alexa 模式：仅收录带有效根签名的商号，支持栏目审核与权重排序）
    Directory {
        #[arg(long, default_value = "127.0.0.1:8701")]
        listen: String,
        #[arg(long, default_value = "/var/lib/baize-registry-dir")]
        data_dir: PathBuf,
        #[arg(long)]
        directory_id: String,
        #[arg(long)]
        directory_name: String,
        /// 固定的根注册局 Ed25519 公钥（64 位 hex）；无此根签名的商号一律 403 拒收
        #[arg(long)]
        root_pubkey: String,
        /// 栏目审核员管理令牌（通过 X-Curator-Token 请求头校验）
        #[arg(long)]
        curator_token: String,
        /// 可选：根注册局地址（定时增量同步 /api/v1/root/feed 与动态席位配额）
        #[arg(long)]
        root_url: Option<String>,
        /// 可选：平时主动巡检的盟友黄页地址列表（逗号分隔），发现好店后验签入待审队列
        #[arg(long, value_delimiter = ',')]
        peer_directories: Vec<String>,
        /// 初始最大收录席位（默认 50，用的人越多随根 DNS recommendedQuota 弹性扩容）
        #[arg(long, default_value_t = 50)]
        max_listings: usize,
        /// 是否自动通过收录（仅用于全量总榜，专业策展黄页默认 false 须审核员审批）
        #[arg(long)]
        auto_approve: bool,
        #[arg(long)]
        tls_cert: Option<PathBuf>,
        #[arg(long)]
        tls_key: Option<PathBuf>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeartbeatBody {
    merchant_id: String,
    merchant_token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubscribeBody {
    directory_id: String,
    name: String,
    ingest_url: String,
    #[serde(default)]
    heartbeat_url: Option<String>,
    #[serde(default)]
    public_url: String,
    #[serde(default)]
    city: String,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    endorsed_directories: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DirectoryFeedbackBody {
    directory_id: String,
    outcome: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DirectoryEndorseBody {
    directory_id: String,
    endorsed_directories: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IngestBody {
    attestation: baize_acp::RootAttestation,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DirHeartbeatBody {
    merchant_id: String,
    ts: i64,
}

async fn handle_root_req(svc: Arc<RootService>, req: HttpRequest) -> HttpResponse {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/v1/root/pubkey") => HttpResponse::ok(serde_json::json!({
            "ok": true,
            "rootPubkey": svc.root_pubkey(),
            "rootKeyId": svc.root_key_id(),
        })),
        ("POST", "/api/v1/root/register") => {
            let body: RegisterMerchantRequest = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            match svc.register(body).await {
                Ok(out) => {
                    push_attestation_to_subscribers(out.attestation.clone(), out.push_targets)
                        .await;
                    HttpResponse::ok(serde_json::json!({
                        "ok": true,
                        "attestation": out.attestation,
                        "merchantToken": out.merchant_token,
                    }))
                }
                Err(e) => HttpResponse::err(400, &e.to_string()),
            }
        }
        ("POST", "/api/v1/root/heartbeat") => {
            let body: HeartbeatBody = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            match svc.heartbeat(&body.merchant_id, &body.merchant_token) {
                Ok((ts, targets)) => {
                    push_heartbeat_to_subscribers(body.merchant_id, ts, targets).await;
                    HttpResponse::ok(serde_json::json!({ "ok": true, "ts": ts }))
                }
                Err(e) => HttpResponse::err(403, &e.to_string()),
            }
        }
        ("POST", "/api/v1/root/revoke") => {
            let body: HeartbeatBody = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            match svc.revoke(&body.merchant_id, &body.merchant_token) {
                Ok((att, targets)) => {
                    push_attestation_to_subscribers(att.clone(), targets).await;
                    HttpResponse::ok(serde_json::json!({ "ok": true, "attestation": att }))
                }
                Err(e) => HttpResponse::err(403, &e.to_string()),
            }
        }
        ("POST", "/api/v1/root/subscribers") => {
            let body: SubscribeBody = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            let sub = DirectorySubscriber {
                directory_id: body.directory_id,
                name: body.name,
                ingest_url: body.ingest_url,
                heartbeat_url: body.heartbeat_url,
                public_url: body.public_url,
                city: body.city,
                categories: body.categories,
                reputation_score: 1.0,
                pagerank_weight: 1.0,
                endorsed_directories: body.endorsed_directories,
                untrusted_incidents: 0,
                good_feedback: 0,
                bad_feedback: 0,
                active_users: 0,
                recommended_quota: 50,
                blocked: false,
                block_reason: String::new(),
                subscribed_at: chrono::Utc::now().timestamp(),
            };
            match svc.subscribe_directory(sub) {
                Ok(saved) => HttpResponse::ok(serde_json::json!({ "ok": true, "subscriber": saved })),
                Err(e) => HttpResponse::err(400, &e.to_string()),
            }
        }
        ("POST", "/api/v1/root/directories/endorse") => {
            let body: DirectoryEndorseBody = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            match svc.set_directory_endorsements(&body.directory_id, body.endorsed_directories) {
                Ok(saved) => HttpResponse::ok(serde_json::json!({ "ok": true, "subscriber": saved })),
                Err(e) => HttpResponse::err(404, &e.to_string()),
            }
        }
        ("GET", "/api/v1/root/directories/check") => {
            let id = req.query.get("id").map(String::as_str).unwrap_or("");
            if id.trim().is_empty() {
                return HttpResponse::err(400, "query param 'id' (directoryId) is required");
            }
            let city = req.query.get("city").map(String::as_str);
            let category = req.query.get("category").map(String::as_str);
            let decision = svc.check_directory(id, city, category);
            HttpResponse::ok(serde_json::to_value(decision).unwrap_or_default())
        }
        ("GET", "/api/v1/root/directories") => {
            let city = req.query.get("city").map(String::as_str);
            let category = req.query.get("category").map(String::as_str);
            let limit = req
                .query
                .get("limit")
                .and_then(|s| s.parse().ok())
                .unwrap_or(10);
            let dirs = svc.list_recommended_directories(city, category, limit);
            HttpResponse::ok(serde_json::json!({
                "ok": true,
                "rootPubkey": svc.root_pubkey(),
                "rootKeyId": svc.root_key_id(),
                "directories": dirs,
            }))
        }
        ("POST", "/api/v1/root/directories/feedback") => {
            let body: DirectoryFeedbackBody = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            match svc.record_directory_feedback(&body.directory_id, &body.outcome) {
                Ok((rep, pr)) => HttpResponse::ok(serde_json::json!({
                    "ok": true,
                    "directoryId": body.directory_id,
                    "reputationScore": rep,
                    "pagerankWeight": pr,
                })),
                Err(e) => HttpResponse::err(404, &e.to_string()),
            }
        }
        ("GET", "/api/v1/root/feed") => {
            let since: u64 = req
                .query
                .get("since_seq")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let (current_seq, items) = svc.feed_since(since);
            HttpResponse::ok(serde_json::json!({
                "ok": true,
                "currentSeq": current_seq,
                "rootPubkey": svc.root_pubkey(),
                "items": items,
            }))
        }
        _ => HttpResponse::err(404, "not found"),
    }
}

async fn handle_dir_req(svc: Arc<DirectoryService>, req: HttpRequest) -> HttpResponse {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/v1/directory/info") => HttpResponse::ok(svc.info()),
        ("POST", "/api/v1/directory/ingest") => {
            let body: IngestBody = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            match svc.ingest(body.attestation) {
                Ok(status) => HttpResponse::ok(serde_json::json!({ "ok": true, "status": status })),
                Err(e) => HttpResponse::err(403, &e.to_string()),
            }
        }
        ("POST", "/api/v1/directory/heartbeat") => {
            let body: DirHeartbeatBody = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            let updated = svc.record_heartbeat(&body.merchant_id, body.ts);
            HttpResponse::ok(serde_json::json!({ "ok": true, "updated": updated }))
        }
        ("GET", "/api/v1/directory/pending") => {
            if let Err(e) = svc.verify_curator(req.headers.get("x-curator-token").map(String::as_str)) {
                return HttpResponse::err(401, &e.to_string());
            }
            HttpResponse::ok(serde_json::json!({ "ok": true, "pending": svc.list_pending() }))
        }
        ("POST", "/api/v1/directory/curate") => {
            if let Err(e) = svc.verify_curator(req.headers.get("x-curator-token").map(String::as_str)) {
                return HttpResponse::err(401, &e.to_string());
            }
            let body: CurateRequest = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            match svc.curate(body) {
                Ok(listing) => HttpResponse::ok(serde_json::json!({ "ok": true, "listing": listing })),
                Err(e) => HttpResponse::err(404, &e.to_string()),
            }
        }
        ("POST", "/api/v1/directory/probe") => {
            if let Err(e) = svc.verify_curator(req.headers.get("x-curator-token").map(String::as_str)) {
                return HttpResponse::err(401, &e.to_string());
            }
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct P { merchant_id: String }
            let body: P = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            match svc.probe_merchant(&body.merchant_id).await {
                Ok(report) => HttpResponse::ok(serde_json::json!({ "ok": true, "report": report })),
                Err(e) => HttpResponse::err(400, &e.to_string()),
            }
        }
        ("POST", "/api/v1/directory/crawl") => {
            if let Err(e) = svc.verify_curator(req.headers.get("x-curator-token").map(String::as_str)) {
                return HttpResponse::err(401, &e.to_string());
            }
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct P { peer_url: String }
            let body: P = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            match svc.crawl_peer_directory(&body.peer_url).await {
                Ok(n) => HttpResponse::ok(serde_json::json!({ "ok": true, "ingested": n })),
                Err(e) => HttpResponse::err(400, &e.to_string()),
            }
        }
        ("GET", "/api/v1/directory/search") => {
            let params = DirectorySearchParams {
                q: req.query.get("q").cloned(),
                category: req.query.get("category").cloned(),
                city: req.query.get("city").cloned(),
                lat: req.query.get("lat").and_then(|s| s.parse().ok()),
                lng: req.query.get("lng").and_then(|s| s.parse().ok()),
                max_km: req.query.get("max_km").and_then(|s| s.parse().ok()),
                only_online: req
                    .query
                    .get("only_online")
                    .map(|s| s == "1" || s.eq_ignore_ascii_case("true"))
                    .unwrap_or(false),
            };
            let listings = svc.search(&params);
            let info = svc.info();
            HttpResponse::ok(serde_json::json!({
                "ok": true,
                "kind": "directory",
                "directoryId": info["directoryId"],
                "directoryName": info["directoryName"],
                "rootPubkey": info["rootPubkey"],
                "quotaUsed": info["quotaUsed"],
                "quotaMax": info["quotaMax"],
                "listings": listings,
            }))
        }
        _ => HttpResponse::err(404, "not found"),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Root {
            listen,
            data_dir,
            tls_cert,
            tls_key,
            skip_live_probe,
        } => {
            let svc = Arc::new(RootService::open(&data_dir, skip_live_probe)?);
            tracing::info!(
                "Baize Root Registry ready: root_pubkey={} key_id={}",
                svc.root_pubkey(),
                svc.root_key_id()
            );
            http::serve(&listen, tls_cert.as_deref(), tls_key.as_deref(), move |req| {
                handle_root_req(svc.clone(), req)
            })
            .await
        }
        Cmd::Directory {
            listen,
            data_dir,
            directory_id,
            directory_name,
            root_pubkey,
            curator_token,
            root_url,
            peer_directories,
            max_listings,
            auto_approve,
            tls_cert,
            tls_key,
        } => {
            let dir_id_for_sync = directory_id.clone();
            let svc = Arc::new(DirectoryService::open(
                &data_dir,
                directory_id,
                directory_name,
                root_pubkey,
                curator_token,
                auto_approve,
            )?);
            svc.set_max_listings(max_listings);

            // Background incremental feed sync + dynamic quota sync from Root Registry
            if let Some(rurl) = root_url {
                let sync_svc = svc.clone();
                let base = rurl.trim_end_matches('/').to_string();
                tokio::spawn(async move {
                    let client = reqwest::Client::builder()
                        .timeout(Duration::from_secs(10))
                        .build()
                        .ok();
                    loop {
                        if let Some(ref c) = client {
                            let since = sync_svc.last_synced_seq();
                            let url = format!("{base}/api/v1/root/feed?since_seq={since}");
                            if let Ok(resp) = c.get(&url).send().await
                                && let Ok(v) = resp.json::<serde_json::Value>().await
                                && let Some(arr) = v.get("items").and_then(|x| x.as_array())
                            {
                                for item in arr {
                                    if let Ok(att) =
                                        serde_json::from_value::<baize_acp::RootAttestation>(
                                            item.clone(),
                                        )
                                    {
                                        let _ = sync_svc.ingest(att);
                                    }
                                }
                            }
                            // Sync dynamic quota granted by Root DNS based on active usage & PageRank
                            let qurl = format!(
                                "{base}/api/v1/root/directories/check?id={}",
                                urlencoding::encode(&dir_id_for_sync)
                            );
                            if let Ok(resp) = c.get(&qurl).send().await
                                && let Ok(dec) = resp.json::<baize_acp::DirectoryGateDecision>().await
                                && dec.allowed
                                && dec.recommended_quota > 0
                            {
                                sync_svc.set_max_listings(dec.recommended_quota as usize);
                            }
                        }
                        tokio::time::sleep(Duration::from_secs(30)).await;
                    }
                });
            }

            // Periodic peer-directory crawling: discover good root-attested stores from peer Alexa dirs
            if !peer_directories.is_empty() {
                let crawl_svc = svc.clone();
                tokio::spawn(async move {
                    loop {
                        for peer in &peer_directories {
                            if !peer.trim().is_empty() {
                                let _ = crawl_svc.crawl_peer_directory(peer.trim()).await;
                            }
                        }
                        tokio::time::sleep(Duration::from_secs(120)).await;
                    }
                });
            }

            http::serve(&listen, tls_cert.as_deref(), tls_key.as_deref(), move |req| {
                handle_dir_req(svc.clone(), req)
            })
            .await
        }
    }
}
