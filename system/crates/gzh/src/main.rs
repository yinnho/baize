//! `aginx-gzh` CLI — JSON-envelope multi-account WeChat Official Account (公众号助手) tool.

use std::io::Read;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use serde_json::json;

use aginx_gzh::api::upload_permanent_image;
use aginx_gzh::store::{
    list_accounts, list_publish_requests, load_account, remove_account, update_profile,
    update_proxy, update_publish_policy, AccountType, PublishPolicy,
};
use aginx_gzh::{
    approve_publish_request, authorize_account, check_egress_ips, check_publish_status,
    delete_draft, get_draft, list_drafts, list_materials, list_published, overview_json,
    post_article_flow, post_newspic_flow, reject_publish_request, submit_publish, swap_draft_cover,
    verify_account, AuthRequest, PostArticleRequest, PostNewspicRequest,
};

#[derive(Parser)]
#[command(name = "aginx-gzh", about = "白泽多公众号助手（gzh-post 图文 / gzh-image 小绿书 / 草稿箱 / 门禁发布）")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 列出全部已绑定公众号与待确认发表请求（绝不打印 AppSecret）
    Accounts,
    /// 绑定或更新一个公众号（AppSecret 从 stdin 或环境变量 BAIZE_GZH_APP_SECRET 读入）
    Auth {
        #[arg(long)]
        appid: String,
        #[arg(long, default_value = "")]
        name: String,
        #[arg(long = "type", default_value = "subscription")]
        account_type: String,
        #[arg(long, default_value_t = false)]
        verified: bool,
        #[arg(long, default_value = "")]
        author: String,
        #[arg(long, default_value = "#07c160")]
        theme_color: String,
        #[arg(long, default_value = "")]
        persona: String,
        /// 可选固定出口代理（默认留空=手机直连 IP；支持 system / http://host:port / socks5h://host:port）
        #[arg(long, default_value = "")]
        proxy: String,
        #[arg(long, default_value = "draft_only")]
        policy: String,
        #[arg(long, default_value_t = false)]
        secret_stdin: bool,
        #[arg(long, default_value_t = false)]
        skip_verify: bool,
    },
    /// 校验指定公众号的 stable_token 与草稿箱连通性
    Verify {
        #[arg(default_value = "")]
        account: String,
    },
    /// 修改单个公众号的发布权限（draft_only | confirm | auto）
    Policy {
        account: String,
        policy: String,
    },
    /// 绑定或切换单个公众号的网络出口（direct=手机直连 IP | system=跟随系统代理 | http:// 或 socks5h:// 自定义代理）
    Proxy {
        account: String,
        proxy: String,
    },
    /// 更新公众号名称、署名、定位人设、主题色或认证标记
    Profile {
        account: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        author: Option<String>,
        #[arg(long)]
        theme_color: Option<String>,
        #[arg(long)]
        persona: Option<String>,
        #[arg(long)]
        verified: Option<bool>,
        #[arg(long = "type")]
        account_type: Option<String>,
        #[arg(long)]
        default_cover_media_id: Option<String>,
    },
    /// 移除一个已绑定的公众号及其本地凭证
    Remove {
        account: String,
    },
    /// 探测本机直连、系统代理与中继器出口 IP（方便填进公众号 IP 白名单）
    EgressIp,
    /// 查看公众号永久图片素材库
    Materials {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long, default_value_t = 12)]
        count: usize,
    },
    /// 上传一张本地图片为永久素材（返回 media_id 与 url）
    UploadImage {
        #[arg(long, default_value = "")]
        account: String,
        path: String,
    },
    /// 查看公众号线上草稿箱列表
    Drafts {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long, default_value_t = 15)]
        count: usize,
    },
    /// 读取单篇草稿详情
    DraftGet {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long)]
        media_id: String,
    },
    /// 删除草稿箱中指定草稿（POST /cgi-bin/draft/delete）
    DraftDelete {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long)]
        media_id: String,
    },
    /// gzh-post 图文建稿流（Markdown 自动转微信排版 HTML + 封面/正文图上传 + 落草稿箱）
    Post {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long)]
        title: String,
        #[arg(long, default_value = "")]
        author: String,
        #[arg(long, default_value = "")]
        digest: String,
        #[arg(long, default_value = "")]
        markdown: String,
        #[arg(long, default_value = "")]
        markdown_file: String,
        #[arg(long, default_value = "")]
        content_html: String,
        #[arg(long, default_value = "")]
        cover: String,
        #[arg(long, default_value = "")]
        thumb_media_id: String,
        #[arg(long = "image")]
        images: Vec<String>,
        #[arg(long, default_value_t = 1)]
        open_comment: u8,
    },
    /// gzh-image 小绿书贴图建稿流（批量传永久素材 + newspic 图片消息草稿）
    Newspic {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long)]
        title: String,
        #[arg(long, default_value = "")]
        content: String,
        #[arg(long = "image")]
        images: Vec<String>,
        #[arg(long, default_value_t = 1)]
        open_comment: u8,
    },
    /// 只换指定草稿封面（不改正文、不建重复草稿）
    SwapCover {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long)]
        media_id: String,
        #[arg(long)]
        cover: String,
        #[arg(long, default_value_t = 0)]
        index: usize,
    },
    /// 提交发表草稿（--from-agent 强制遵守账号 publish_policy 边界）
    Publish {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long)]
        media_id: String,
        #[arg(long, default_value = "")]
        title: String,
        #[arg(long, default_value_t = false)]
        from_agent: bool,
    },
    /// 查询异步发表状态（freepublish/get）
    PublishStatus {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long)]
        publish_id: String,
    },
    /// 查看公众号已发表文章列表
    Published {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long, default_value_t = 10)]
        count: usize,
    },
    /// 查看待确认发表请求列表
    Requests {
        #[arg(long, default_value_t = false)]
        all: bool,
    },
    /// 审批并执行一条待确认发表请求
    Approve { request_id: String },
    /// 取消一条待确认发表请求
    Reject { request_id: String },
}

fn run() -> Result<serde_json::Value> {
    let cli = Cli::parse();
    let home = baize_common::home_dir();
    match cli.cmd {
        Cmd::Accounts => Ok(overview_json(&home)),
        Cmd::Auth {
            appid,
            name,
            account_type,
            verified,
            author,
            theme_color,
            persona,
            proxy,
            policy,
            secret_stdin,
            skip_verify,
        } => {
            let at = AccountType::parse(&account_type)
                .ok_or_else(|| anyhow::anyhow!("未知公众号类型：{account_type}（可选 subscription / service）"))?;
            let pol = PublishPolicy::parse(&policy)
                .ok_or_else(|| anyhow::anyhow!("未知发布策略：{policy}（可选 draft_only / confirm / auto）"))?;
            let secret = if secret_stdin {
                let mut s = String::new();
                std::io::stdin().read_to_string(&mut s)?;
                s
            } else if let Ok(v) = std::env::var("BAIZE_GZH_APP_SECRET")
                && !v.trim().is_empty()
            {
                v
            } else {
                bail!("请通过 --secret-stdin 或环境变量 BAIZE_GZH_APP_SECRET 提供 AppSecret");
            };
            let rep = authorize_account(
                &home,
                AuthRequest {
                    appid,
                    secret,
                    nickname: name,
                    account_type: at,
                    verified,
                    author,
                    theme_color,
                    persona,
                    proxy,
                    publish_policy: pol,
                    skip_verify,
                },
            )?;
            Ok(serde_json::to_value(rep)?)
        }
        Cmd::Verify { account } => Ok(serde_json::to_value(verify_account(&home, &account)?)?),
        Cmd::Policy { account, policy } => {
            let p = PublishPolicy::parse(&policy)
                .ok_or_else(|| anyhow::anyhow!("未知发布策略：{policy}"))?;
            Ok(serde_json::to_value(update_publish_policy(&home, &account, p)?)?)
        }
        Cmd::Proxy { account, proxy } => {
            Ok(serde_json::to_value(update_proxy(&home, &account, &proxy)?)?)
        }
        Cmd::Profile {
            account,
            name,
            author,
            theme_color,
            persona,
            verified,
            account_type,
            default_cover_media_id,
        } => {
            let at = match account_type {
                Some(ref s) => Some(
                    AccountType::parse(s)
                        .ok_or_else(|| anyhow::anyhow!("未知公众号类型：{s}"))?,
                ),
                None => None,
            };
            let acc = update_profile(
                &home,
                &account,
                name.as_deref(),
                author.as_deref(),
                theme_color.as_deref(),
                persona.as_deref(),
                verified,
                at,
                default_cover_media_id.as_deref(),
            )?;
            Ok(serde_json::to_value(acc)?)
        }
        Cmd::Remove { account } => Ok(serde_json::to_value(remove_account(&home, &account)?)?),
        Cmd::EgressIp => Ok(check_egress_ips()),
        Cmd::Materials { account, count } => {
            let (acc, total, items) = list_materials(&home, &account, count)?;
            Ok(json!({ "account": acc, "total": total, "items": items }))
        }
        Cmd::UploadImage { account, path } => {
            let acc = load_account(&home, &account)?;
            let (media_id, url) = upload_permanent_image(&home, &acc, &path)?;
            Ok(json!({ "account_id": acc.id, "media_id": media_id, "url": url }))
        }
        Cmd::Drafts { account, count } => {
            let (acc, total, drafts) = list_drafts(&home, &account, count)?;
            Ok(json!({
                "account": acc,
                "total": total,
                "drafts": drafts,
                "pending_requests": list_publish_requests(&home, true),
            }))
        }
        Cmd::DraftGet { account, media_id } => {
            let (acc, detail) = get_draft(&home, &account, &media_id)?;
            Ok(json!({ "account": acc, "draft": detail }))
        }
        Cmd::DraftDelete { account, media_id } => {
            let acc = delete_draft(&home, &account, &media_id)?;
            Ok(json!({ "account_id": acc.id, "deleted_media_id": media_id }))
        }
        Cmd::Post {
            account,
            title,
            author,
            digest,
            markdown,
            markdown_file,
            content_html,
            cover,
            thumb_media_id,
            images,
            open_comment,
        } => {
            let md = if !markdown_file.trim().is_empty() {
                std::fs::read_to_string(markdown_file.trim())?
            } else {
                markdown
            };
            let res = post_article_flow(
                &home,
                PostArticleRequest {
                    account,
                    title,
                    author,
                    digest,
                    markdown: md,
                    content_html,
                    cover_path: cover,
                    thumb_media_id,
                    inline_images: images,
                    need_open_comment: open_comment,
                },
            )?;
            Ok(serde_json::to_value(res)?)
        }
        Cmd::Newspic {
            account,
            title,
            content,
            images,
            open_comment,
        } => {
            let res = post_newspic_flow(
                &home,
                PostNewspicRequest {
                    account,
                    title,
                    content,
                    image_paths: images,
                    need_open_comment: open_comment,
                },
            )?;
            Ok(serde_json::to_value(res)?)
        }
        Cmd::SwapCover {
            account,
            media_id,
            cover,
            index,
        } => {
            let (thumb_media_id, url) = swap_draft_cover(&home, &account, &media_id, &cover, index)?;
            Ok(json!({
                "media_id": media_id,
                "thumb_media_id": thumb_media_id,
                "url": url,
            }))
        }
        Cmd::Publish {
            account,
            media_id,
            title,
            from_agent,
        } => Ok(serde_json::to_value(submit_publish(
            &home, &account, &media_id, &title, from_agent,
        )?)?),
        Cmd::PublishStatus {
            account,
            publish_id,
        } => Ok(serde_json::to_value(check_publish_status(
            &home,
            &account,
            &publish_id,
        )?)?),
        Cmd::Published { account, count } => {
            let (acc, total, items) = list_published(&home, &account, count)?;
            Ok(json!({ "account": acc, "total": total, "items": items }))
        }
        Cmd::Requests { all } => Ok(json!({
            "accounts": list_accounts(&home),
            "requests": list_publish_requests(&home, !all),
        })),
        Cmd::Approve { request_id } => {
            Ok(serde_json::to_value(approve_publish_request(&home, &request_id)?)?)
        }
        Cmd::Reject { request_id } => {
            Ok(serde_json::to_value(reject_publish_request(&home, &request_id)?)?)
        }
    }
}

fn main() {
    match run() {
        Ok(data) => {
            println!("{}", json!({ "ok": true, "data": data }));
        }
        Err(e) => {
            println!("{}", json!({ "ok": false, "error": e.to_string() }));
            std::process::exit(1);
        }
    }
}
