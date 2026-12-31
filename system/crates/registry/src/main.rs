//! `baize-registry` CLI — Single binary running either:
//! - `baize-registry root`: Baize Root Merchant Registry (Ed25519 attestation issuer + push to directories)
//! - `baize-registry directory`: Curated Alexa/DMOZ Directory (curator review & ranking, strictly root-verified)

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, Subcommand};
use serde::Deserialize;

use baize_registry::concierge::{ConciergeJoinService, DEFAULT_ILINK_API_BASE};
use baize_registry::directory::{CurateRequest, DirectorySearchParams, DirectoryService};
use baize_registry::http::{self, HttpRequest, HttpResponse};
use baize_registry::importer::{
    import_from_diting, import_from_file, import_from_menu_photo, import_from_text,
    register_shop_with_root, write_shop_bundle_with_options, SourcePlatform, StoreProfile,
};
use baize_registry::operator::{import_guest_seed_file, OperatorConfig, OperatorService};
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
        /// 分布式多根联邦：信任的其他独立根注册局 Ed25519 公钥（逗号分隔，支持密钥轮换与多公证）
        #[arg(long, value_delimiter = ',')]
        federated_roots: Vec<String>,
        /// 分布式多根联邦：定时增量 Gossip 同步的盟友根注册局地址（逗号分隔）
        #[arg(long, value_delimiter = ',')]
        peer_roots: Vec<String>,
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
        /// 固定的根注册局 Ed25519 公钥（64 位 hex）；无受信任根签名的商号一律 403 拒收
        #[arg(long)]
        root_pubkey: String,
        /// 可选：多根联邦额外信任的其他根注册局公钥（逗号分隔）
        #[arg(long, value_delimiter = ',')]
        extra_root_pubkeys: Vec<String>,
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
        /// 可选：开启自托管微信 iLink `/join` 动态领码接客页，指向该节点的 `/home/channels/weixin` 目录
        #[arg(long)]
        concierge_weixin_dir: Option<PathBuf>,
        /// 可选：黄页运营商自主设置的单机 iLink 接客会话参考上限（0 = 不限，完全由黄页方决定）
        #[arg(long, default_value_t = 0)]
        concierge_max_sessions: usize,
        /// 可选：覆盖微信 iLink API 地址（默认 https://ilinkai.weixin.qq.com，测试可指向本地 mock）
        #[arg(long, default_value = DEFAULT_ILINK_API_BASE)]
        ilink_api_base: String,
        #[arg(long)]
        tls_cert: Option<PathBuf>,
        #[arg(long)]
        tls_key: Option<PathBuf>,
    },
    /// 商号机一键搬店：从美团/饿了么/淘宝/京东/抖音（商家后台 diting / 公开链接 / 导出 CSV·JSON / 菜单图）一键生成 /home/shop + 点单小程序 + 双码桌贴 + 可选根注册
    ImportShop {
        /// 目标商号目录（默认 /home/shop）
        #[arg(long, default_value = "/home/shop")]
        shop_dir: PathBuf,
        /// 商号名称（如不填则尝试从导入源自动提取）
        #[arg(long)]
        title: Option<String>,
        #[arg(long, default_value = "")]
        tagline: String,
        #[arg(long, default_value = "food")]
        category: String,
        #[arg(long, default_value = "")]
        city: String,
        #[arg(long, default_value = "")]
        address: String,
        #[arg(long, default_value = "09:00-22:00")]
        hours: String,
        #[arg(long, default_value = "")]
        delivery_note: String,
        #[arg(long, default_value = "")]
        phone: String,
        /// 来源平台提示：auto | meituan | eleme | taobao | jd | douyin | generic
        #[arg(long)]
        platform: Option<String>,
        /// 通道 C：导入平台导出的 CSV / TSV / JSON 商品表或文本菜单文件
        #[arg(long)]
        from_file: Option<PathBuf>,
        /// 通道 A/B：通过本地 diting 抓取美团/饿了么/淘宝/京东/抖音店铺链接或已登录商家后台
        #[arg(long)]
        from_diting: Option<String>,
        /// 本地 diting HTTP 地址（默认 http://127.0.0.1:9222）
        #[arg(long, default_value = "http://127.0.0.1:9222")]
        diting_url: String,
        /// 通道 A：商家在本地 diting 扫码登录后拿到的 session_id（0 风控读取自家后台全量商品）
        #[arg(long)]
        diting_session: Option<String>,
        /// 通道 D（纯文本）：直接传入文本菜单内容
        #[arg(long)]
        from_text: Option<String>,
        /// 通道 D（拍照识别）：传入纸质菜单/价目表图片路径，调多模态模型结构化入库
        #[arg(long)]
        from_menu_photo: Option<PathBuf>,
        /// 多模态识别模型名称（仅 --from-menu-photo 使用）
        #[arg(long, default_value = "gpt-4o-mini")]
        vision_model: String,
        /// 关联的地推黄页 directoryId（自动写入 gateway-merchant.toml 推荐黄页）
        #[arg(long, default_value = "")]
        directory_id: String,
        /// 地推黄页的公开微信领用入口 URL（如 https://food.sz.example/join，渲染到桌贴左码）
        #[arg(long, default_value = "")]
        directory_join_url: String,
        /// 本商号的强制 TLS `agent://` 地址（渲染到桌贴右码，同时用于一键注册根注册局）
        #[arg(long, default_value = "")]
        agent_uri: String,
        /// 可选：商号配套 baize.app.v1 清单公开 URL
        #[arg(long)]
        app_manifest_url: Option<String>,
        /// 可选：导入完成后一键向白泽根注册局注册并自动推送给优质黄页
        #[arg(long)]
        register_root: Option<String>,
        /// 增量合并已有 menu.json（按商品 ID/名称更新价格库存，不重复建项）
        #[arg(long)]
        merge: bool,
        /// 自动探测本机公网 IPv6 地址并置顶写入自证 MerchantManifest.endpoints（0-hop P2P 直连优先）
        #[arg(long)]
        auto_ipv6: bool,
    },
    /// 独立种子运营商模式：任何一台白泽机（无需自建黄页）一键开放微信 iLink `/join` 接客、私域管理与客人偏好「携号转网」导出
    Operator {
        #[arg(long, default_value = "127.0.0.1:8702")]
        listen: String,
        /// 白泽家目录（默认 /home，自动复用 /home/jianmu/directories.json 与 /home/directory/）
        #[arg(long, default_value = "/home")]
        home_dir: PathBuf,
        /// 微信频道目录（默认 <home_dir>/channels/weixin，aginx-channels 5 秒内自动热加载新扫码客人）
        #[arg(long)]
        weixin_dir: Option<PathBuf>,
        /// 运营商节点标识（如 geek-seed-01）
        #[arg(long)]
        operator_id: String,
        /// 对外展示的运营商/白泽站名称（如「老张的白泽种子站」）
        #[arg(long)]
        brand_name: String,
        /// 可选：给微信客人的欢迎语
        #[arg(long, default_value = "")]
        welcome_note: String,
        /// 运营商管理令牌（保护 /users /revoke /export，通过 X-Operator-Token 校验）
        #[arg(long)]
        admin_token: String,
        /// 可选：本机承载的在线微信 iLink 会话上限（0 = 不限，完全由机主/运营商自主决定）
        #[arg(long, default_value_t = 0)]
        max_sessions: usize,
        /// 可选：每名微信客人每日免费对话轮次上限（0 = 不限，方便机主防刷爆额度或做会员分层）
        #[arg(long, default_value_t = 0)]
        daily_turns_limit: usize,
        /// 可选：本机满载时自动分流跳转至备用白泽节点的 /join 地址
        #[arg(long)]
        overflow_join_url: Option<String>,
        /// 可选：同时对外提供 /shop/app/{app.json,index.html} 只读静态托管（供商号配套小程序使用）
        #[arg(long)]
        shop_app_dir: Option<PathBuf>,
        /// 可选：覆盖微信 iLink API 地址（测试可指向本地 mock）
        #[arg(long, default_value = DEFAULT_ILINK_API_BASE)]
        ilink_api_base: String,
        /// 可选：通过任意众包 aginx-relay 出站反向隧道暴露 /join 与 /shop/app/*（NAT 后零公网 IP 零入站端口！）
        #[arg(long)]
        relay: Option<String>,
        #[arg(long)]
        relay_id: Option<String>,
        #[arg(long)]
        relay_secret: Option<String>,
        #[arg(long)]
        relay_tls_domain: Option<String>,
        #[arg(long)]
        relay_insecure_loopback: bool,
        #[arg(long)]
        tls_cert: Option<PathBuf>,
        #[arg(long)]
        tls_key: Option<PathBuf>,
    },
    /// 携号转网一键导入：将从种子运营商导出的 `baize.seed.export.v1` 迁移包导入新白泽手机（合并偏好与黄页源）
    ImportSeed {
        /// 导出的迁移包 JSON 路径
        #[arg(long)]
        file: PathBuf,
        /// 目标新白泽机家目录（默认 /home）
        #[arg(long, default_value = "/home")]
        home_dir: PathBuf,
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
    directory_pubkey: String,
    #[serde(default)]
    city: String,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    endorsed_directories: Vec<String>,
    #[serde(default)]
    directory_token: Option<String>,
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
    #[serde(default)]
    endorsed_directories: Vec<String>,
    #[serde(default)]
    directory_token: Option<String>,
    #[serde(default)]
    signed_endorsement: Option<baize_acp::SignedDirectoryEndorsement>,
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
            "trustedRootPubkeys": svc.all_trusted_root_pubkeys(),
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
            let provided_tok = req
                .headers
                .get("x-directory-token")
                .map(String::as_str)
                .or(body.directory_token.as_deref());
            let sub = DirectorySubscriber {
                directory_id: body.directory_id,
                name: body.name,
                ingest_url: body.ingest_url,
                heartbeat_url: body.heartbeat_url,
                public_url: body.public_url,
                directory_pubkey: body.directory_pubkey,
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
            match svc.subscribe_directory(sub, provided_tok) {
                Ok((saved, issued_token)) => {
                    let mut resp = serde_json::json!({ "ok": true, "subscriber": saved });
                    if let Some(tok) = issued_token {
                        resp["directoryToken"] = serde_json::json!(tok);
                    }
                    HttpResponse::ok(resp)
                }
                Err(e) => {
                    let status = if e.to_string().contains("安全拦截") { 403 } else { 400 };
                    HttpResponse::err(status, &e.to_string())
                }
            }
        }
        ("POST", "/api/v1/root/directories/endorse") => {
            let body: DirectoryEndorseBody = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            let provided_tok = req
                .headers
                .get("x-directory-token")
                .map(String::as_str)
                .or(body.directory_token.as_deref());
            let list = if !body.endorsed_directories.is_empty() {
                body.endorsed_directories
            } else if let Some(ref doc) = body.signed_endorsement {
                doc.endorsed_ids.clone()
            } else {
                Vec::new()
            };
            match svc.set_directory_endorsements(
                &body.directory_id,
                list,
                provided_tok,
                body.signed_endorsement.as_ref(),
            ) {
                Ok(saved) => HttpResponse::ok(serde_json::json!({ "ok": true, "subscriber": saved })),
                Err(e) => {
                    let status = if e.to_string().contains("安全拦截") || e.to_string().contains("签名") {
                        403
                    } else {
                        404
                    };
                    HttpResponse::err(status, &e.to_string())
                }
            }
        }
        ("POST", "/api/v1/root/directories/fraud-proof") => {
            let proof: baize_acp::DirectoryFraudProof = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(e) => return HttpResponse::err(400, &format!("invalid fraud proof JSON: {e}")),
            };
            match svc.submit_fraud_proof(&proof) {
                Ok((rep, pr)) => HttpResponse::ok(serde_json::json!({
                    "ok": true,
                    "blocked": true,
                    "directoryId": proof.directory_id,
                    "reputationScore": rep,
                    "pagerankWeight": pr,
                })),
                Err(e) => HttpResponse::err(403, &e.to_string()),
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
            let src_key = req
                .headers
                .get("x-baize-device-id")
                .or_else(|| req.headers.get("x-forwarded-for"))
                .map(String::as_str)
                .unwrap_or("anon");
            match svc.record_directory_feedback(&body.directory_id, &body.outcome, src_key) {
                Ok((rep, pr)) => HttpResponse::ok(serde_json::json!({
                    "ok": true,
                    "directoryId": body.directory_id,
                    "reputationScore": rep,
                    "pagerankWeight": pr,
                })),
                Err(e) => {
                    let msg = e.to_string();
                    let status = if msg.contains("频控") {
                        429
                    } else if msg.contains("安全拦截") {
                        403
                    } else {
                        404
                    };
                    HttpResponse::err(status, &msg)
                }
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

async fn handle_dir_req(
    svc: Arc<DirectoryService>,
    concierge: Option<Arc<ConciergeJoinService>>,
    peer_refs: Arc<Vec<baize_acp::DirectoryPeerRef>>,
    req: HttpRequest,
) -> HttpResponse {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/join") => match concierge {
            Some(c) => HttpResponse::html(200, c.render_join_html()),
            None => HttpResponse::err(
                404,
                "本黄页节点未开启微信 iLink 自托管领码页（启动时传 --concierge-weixin-dir 即可开启）",
            ),
        },
        ("POST", "/api/v1/directory/concierge/qr") => match concierge {
            Some(c) => match c.create_qr().await {
                Ok((status, body)) => HttpResponse::json(status, &body),
                Err(e) => HttpResponse::err(502, &e.to_string()),
            },
            None => HttpResponse::err(404, "concierge mode not enabled on this directory node"),
        },
        ("GET", "/api/v1/directory/concierge/qr/status") => match concierge {
            Some(c) => {
                let token = req.query.get("token").map(String::as_str).unwrap_or("");
                let base = req.query.get("base").map(String::as_str);
                match c.poll_status(token, base).await {
                    Ok(v) => HttpResponse::ok(v),
                    Err(e) => HttpResponse::err(400, &e.to_string()),
                }
            }
            None => HttpResponse::err(404, "concierge mode not enabled on this directory node"),
        },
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
        ("GET", "/api/v1/directory/peers") => match svc.build_signed_peers((*peer_refs).clone()) {
            Ok(doc) => HttpResponse::ok(serde_json::to_value(doc).unwrap_or_default()),
            Err(e) => HttpResponse::err(500, &e.to_string()),
        },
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
            let (signed_at, listing_sigs) = svc.sign_served_listings(&listings);
            let info = svc.info();
            HttpResponse::ok(serde_json::json!({
                "ok": true,
                "kind": "directory",
                "directoryId": info["directoryId"],
                "directoryName": info["directoryName"],
                "directoryPubkey": info["directoryPubkey"],
                "rootPubkey": info["rootPubkey"],
                "quotaUsed": info["quotaUsed"],
                "quotaMax": info["quotaMax"],
                "signedAt": signed_at,
                "listingSigs": listing_sigs,
                "listings": listings,
            }))
        }
        _ => HttpResponse::err(404, "not found"),
    }
}

async fn handle_operator_req(
    svc: Arc<OperatorService>,
    shop_app_dir: Option<Arc<PathBuf>>,
    req: HttpRequest,
) -> HttpResponse {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/shop/app/app.json") => match shop_app_dir {
            Some(dir) => match std::fs::read_to_string(dir.join("app.json")) {
                Ok(raw) => HttpResponse {
                    status: 200,
                    content_type: "application/json; charset=utf-8",
                    body: raw.into_bytes(),
                },
                Err(_) => HttpResponse::err(404, "app.json not found"),
            },
            None => HttpResponse::err(404, "shop app static hosting not enabled"),
        },
        ("GET", "/shop/app/index.html") | ("GET", "/shop/app/") => match shop_app_dir {
            Some(dir) => match std::fs::read_to_string(dir.join("index.html")) {
                Ok(html) => HttpResponse::html(200, html),
                Err(_) => HttpResponse::err(404, "index.html not found"),
            },
            None => HttpResponse::err(404, "shop app static hosting not enabled"),
        },
        ("GET", "/join") => HttpResponse::html(200, svc.concierge.render_join_html()),
        ("GET", "/api/v1/operator/info") => HttpResponse::ok(svc.public_info()),
        ("POST", "/api/v1/operator/qr") | ("POST", "/api/v1/directory/concierge/qr") => {
            match svc.concierge.create_qr().await {
                Ok((status, body)) => HttpResponse::json(status, &body),
                Err(e) => HttpResponse::err(502, &e.to_string()),
            }
        }
        ("GET", "/api/v1/operator/qr/status")
        | ("GET", "/api/v1/directory/concierge/qr/status") => {
            let token = req.query.get("token").map(String::as_str).unwrap_or("");
            let base = req.query.get("base").map(String::as_str);
            match svc.concierge.poll_status(token, base).await {
                Ok(v) => HttpResponse::ok(v),
                Err(e) => HttpResponse::err(400, &e.to_string()),
            }
        }
        ("GET", "/api/v1/operator/users") => {
            if let Err(e) = svc.verify_admin(req.headers.get("x-operator-token").map(String::as_str)) {
                return HttpResponse::err(401, &e.to_string());
            }
            HttpResponse::ok(serde_json::json!({
                "ok": true,
                "operatorId": svc.config.operator_id,
                "users": svc.list_users(),
            }))
        }
        ("POST", "/api/v1/operator/users/revoke") => {
            if let Err(e) = svc.verify_admin(req.headers.get("x-operator-token").map(String::as_str)) {
                return HttpResponse::err(401, &e.to_string());
            }
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct P {
                user: String,
            }
            let body: P = match serde_json::from_slice(&req.body) {
                Ok(b) => b,
                Err(e) => return HttpResponse::err(400, &format!("invalid JSON: {e}")),
            };
            match svc.revoke_user(&body.user) {
                Ok(revoked) => HttpResponse::ok(serde_json::json!({ "ok": true, "revoked": revoked })),
                Err(e) => HttpResponse::err(400, &e.to_string()),
            }
        }
        ("GET", "/api/v1/operator/export") => {
            if let Err(e) = svc.verify_admin(req.headers.get("x-operator-token").map(String::as_str)) {
                return HttpResponse::err(401, &e.to_string());
            }
            let user = req.query.get("user").map(String::as_str).unwrap_or("");
            match svc.export_guest_seed(user) {
                Ok(bundle) => HttpResponse::ok(serde_json::json!({ "ok": true, "bundle": bundle })),
                Err(e) => HttpResponse::err(400, &e.to_string()),
            }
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
            federated_roots,
            peer_roots,
        } => {
            let svc = Arc::new(
                RootService::open(&data_dir, skip_live_probe)?
                    .with_federated_roots(federated_roots),
            );
            tracing::info!(
                "Baize Root Registry ready: root_pubkey={} key_id={} federated_roots={}",
                svc.root_pubkey(),
                svc.root_key_id(),
                svc.all_trusted_root_pubkeys().len()
            );
            // Federated Root Gossip: periodically mirror signed attestations from peer roots
            if !peer_roots.is_empty() {
                let gossip_svc = svc.clone();
                tokio::spawn(async move {
                    let client = reqwest::Client::builder()
                        .timeout(Duration::from_secs(10))
                        .build()
                        .ok();
                    loop {
                        if let Some(ref c) = client {
                            for peer in &peer_roots {
                                let url = format!(
                                    "{}/api/v1/root/feed?since_seq=0",
                                    peer.trim().trim_end_matches('/')
                                );
                                if let Ok(resp) = c.get(&url).send().await
                                    && let Ok(v) = resp.json::<serde_json::Value>().await
                                    && let Some(arr) = v.get("items").and_then(|x| x.as_array())
                                {
                                    for item in arr {
                                        if let Ok(att) = serde_json::from_value::<
                                            baize_acp::RootAttestation,
                                        >(item.clone())
                                        {
                                            let _ = gossip_svc.ingest_federated_attestation(att);
                                        }
                                    }
                                }
                            }
                        }
                        tokio::time::sleep(Duration::from_secs(60)).await;
                    }
                });
            }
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
            extra_root_pubkeys,
            curator_token,
            root_url,
            peer_directories,
            max_listings,
            auto_approve,
            concierge_weixin_dir,
            concierge_max_sessions,
            ilink_api_base,
            tls_cert,
            tls_key,
        } => {
            let dir_id_for_sync = directory_id.clone();
            let concierge = concierge_weixin_dir.map(|wx_dir| {
                tracing::info!(
                    weixin_dir = %wx_dir.display(),
                    max_sessions = concierge_max_sessions,
                    "Directory self-hosted WeChat iLink /join concierge onboarding enabled"
                );
                Arc::new(ConciergeJoinService::new(
                    directory_id.clone(),
                    directory_name.clone(),
                    wx_dir,
                    concierge_max_sessions,
                    ilink_api_base,
                ))
            });
            let peer_refs: Arc<Vec<baize_acp::DirectoryPeerRef>> = Arc::new(
                peer_directories
                    .iter()
                    .enumerate()
                    .filter(|(_, u)| !u.trim().is_empty())
                    .map(|(idx, u)| baize_acp::DirectoryPeerRef {
                        directory_id: format!("peer_{}", idx + 1),
                        name: format!("盟友黄页 #{}", idx + 1),
                        public_url: u.trim().trim_end_matches('/').to_string(),
                        directory_pubkey: String::new(),
                        city: String::new(),
                        categories: Vec::new(),
                    })
                    .collect(),
            );
            let svc = Arc::new(
                DirectoryService::open(
                    &data_dir,
                    directory_id,
                    directory_name,
                    root_pubkey,
                    curator_token,
                    auto_approve,
                )?
                .with_extra_roots(extra_root_pubkeys),
            );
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
                handle_dir_req(svc.clone(), concierge.clone(), peer_refs.clone(), req)
            })
            .await
        }
        Cmd::ImportShop {
            shop_dir,
            title,
            tagline,
            category,
            city,
            address,
            hours,
            delivery_note,
            phone,
            platform,
            from_file,
            from_diting,
            diting_url,
            diting_session,
            from_text,
            from_menu_photo,
            vision_model,
            directory_id,
            directory_join_url,
            agent_uri,
            app_manifest_url,
            register_root,
            merge,
            auto_ipv6,
        } => {
            let (detected_title, detected_plat, items) = if let Some(ref fpath) = from_file {
                import_from_file(fpath, platform.as_deref())?
            } else if from_diting.is_some() || diting_session.is_some() {
                import_from_diting(
                    &diting_url,
                    from_diting.as_deref(),
                    diting_session.as_deref(),
                    platform.as_deref(),
                )
                .await?
            } else if let Some(ref raw_txt) = from_text {
                let p = SourcePlatform::detect(platform.as_deref(), raw_txt);
                let items = import_from_text(raw_txt, p)?;
                (None, p, items)
            } else if let Some(ref img_path) = from_menu_photo {
                let llm_base = std::env::var("BAIZE_LLM_BASE_URL")
                    .or_else(|_| std::env::var("OPENAI_BASE_URL"))
                    .unwrap_or_else(|_| "https://api.openai.com/v1".to_string());
                let llm_key = std::env::var("BAIZE_LLM_API_KEY")
                    .or_else(|_| std::env::var("OPENAI_API_KEY"))
                    .map_err(|_| anyhow::anyhow!("使用 --from-menu-photo 需设置 BAIZE_LLM_API_KEY"))?;
                let (t, items) =
                    import_from_menu_photo(img_path, &llm_base, &llm_key, &vision_model).await?;
                (t, SourcePlatform::Generic, items)
            } else {
                anyhow::bail!(
                    "请指定至少一种导入来源：--from-file <CSV/JSON> | --from-diting <店铺链接> | --diting-session <ID> | --from-text <菜单> | --from-menu-photo <图片>"
                );
            };

            let final_title = title
                .filter(|s| !s.trim().is_empty())
                .or(detected_title)
                .unwrap_or_else(|| "白泽直连商号".to_string());
            let profile = StoreProfile {
                title: final_title,
                tagline,
                category,
                city,
                address,
                hours,
                delivery_note,
                phone,
                source_platform: detected_plat,
                source_url: from_diting.unwrap_or_default(),
                directory_id,
                directory_join_url,
                agent_uri,
                app_manifest_url,
            };

            let mut report =
                write_shop_bundle_with_options(&shop_dir, &profile, &items, merge, auto_ipv6)?;
            if let Some(ref rurl) = register_root {
                let mid = register_shop_with_root(rurl, &profile, &shop_dir).await?;
                report.registered_merchant_id = Some(mid);
            }
            println!("{}", serde_json::to_string_pretty(&report)?);
            Ok(())
        }
        Cmd::Operator {
            listen,
            home_dir,
            weixin_dir,
            operator_id,
            brand_name,
            welcome_note,
            admin_token,
            max_sessions,
            daily_turns_limit,
            overflow_join_url,
            shop_app_dir,
            ilink_api_base,
            relay,
            relay_id,
            relay_secret,
            relay_tls_domain,
            relay_insecure_loopback,
            tls_cert,
            tls_key,
        } => {
            let wx_dir = weixin_dir.unwrap_or_else(|| home_dir.join("channels").join("weixin"));
            let app_dir = shop_app_dir.map(Arc::new);
            let svc = Arc::new(OperatorService::open(
                home_dir,
                wx_dir,
                OperatorConfig {
                    operator_id,
                    brand_name,
                    welcome_note,
                    max_sessions,
                    daily_turns_limit,
                    overflow_join_url,
                },
                admin_token,
                ilink_api_base,
            )?);
            tracing::info!(
                operator = %svc.config.operator_id,
                brand = %svc.config.brand_name,
                max_sessions = svc.config.max_sessions,
                daily_turns_limit = svc.config.daily_turns_limit,
                relay = ?relay,
                "Baize Seed Operator online (/join ready)"
            );
            if let Some(ref r_addr) = relay {
                let rid = relay_id.unwrap_or_else(|| svc.config.operator_id.clone());
                let rsec = relay_secret.unwrap_or_default();
                http::serve_via_relay(
                    r_addr,
                    relay_tls_domain.as_deref(),
                    &rid,
                    &rsec,
                    relay_insecure_loopback,
                    move |req| handle_operator_req(svc.clone(), app_dir.clone(), req),
                )
                .await
            } else {
                http::serve(&listen, tls_cert.as_deref(), tls_key.as_deref(), move |req| {
                    handle_operator_req(svc.clone(), app_dir.clone(), req)
                })
                .await
            }
        }
        Cmd::ImportSeed { file, home_dir } => {
            let report = import_guest_seed_file(&home_dir, &file)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            Ok(())
        }
    }
}
