//! `aginx-dy` CLI — JSON-envelope pure-Rust Douyin Assistant tool.

use anyhow::Result;
use clap::{Parser, Subcommand};
use serde_json::json;

use aginx_dy::api::search_videos;
use aginx_dy::auto_reply::{run_auto_reply, set_auto_reply_config};
use aginx_dy::creator::{
    approve_and_send_comment, cancel_publish_task, creator_2fa_sms, creator_2fa_verify,
    creator_logout, creator_overview_json, creator_poll, creator_qr, creator_set_brand_kb,
    creator_set_persona, creator_status, creator_videos, draft_comment_reply, effective_brand_kb,
    ignore_comment, load_comment_queue, load_creator_state, prepare_publish_task,
    submit_publish_task, sync_comments, update_publish_task,
};
use aginx_dy::store::{list_cards, load_card, load_radar};
use aginx_dy::{
    download_library_card, get_trending, overview_json, parse_and_save, radar_add, radar_remove,
    remove_library_card, save_card_breakdown, scan_radar, transcribe_library_card,
};

#[derive(Parser)]
#[command(
    name = "aginx-dy",
    about = "白泽抖音助手（反算法情报流 / 丢链接无水印拆爆款 / 离线逐字稿 / 抖→微草稿联动）"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 查看本地拆解库与关注雷达总览
    Overview,
    /// 拉取实时抖音热榜 Top 50 与上升榜（零登录）
    Trending {
        #[arg(long, default_value_t = 30)]
        limit: usize,
        #[arg(long, default_value = "")]
        filter: String,
    },
    /// 按主题关键词搜索真实在架抖音视频（经本地 diting + 无水印元数据补全）
    Search {
        query: String,
        #[arg(long, default_value_t = 5)]
        limit: usize,
    },
    /// 解析任意抖音分享口令 / v.douyin.com 短链 / 网页链接 / 作品 ID 并入拆解库
    Parse {
        input: String,
        #[arg(long, default_value_t = false)]
        download: bool,
        #[arg(long, default_value_t = false)]
        transcribe: bool,
    },
    /// 下载指定作品的无水印高清 MP4 与封面图到 /home/files/douyin/
    Download {
        aweme_id: String,
    },
    /// 提取指定作品的离线中文口播逐字稿（纯 Rust symphonia + aginx-asr）
    Transcribe {
        aweme_id: String,
    },
    /// 列出已保存的抖音爆款拆解库
    Library {
        #[arg(long, default_value_t = 30)]
        limit: usize,
    },
    /// 查看单条作品卡片详情（含口播逐字稿与拆解报告）
    Show {
        aweme_id: String,
    },
    /// 删除单条作品卡片及其缓存视频/封面
    Delete {
        aweme_id: String,
    },
    /// 写入白泽生成的爆款拆解报告（黄金 3 秒钩子 + 结构拆解）
    SaveBreakdown {
        aweme_id: String,
        #[arg(long, default_value = "")]
        hook: String,
        #[arg(long, default_value = "")]
        markdown: String,
        #[arg(long)]
        pushed_gzh: Option<String>,
    },
    /// 查看关注雷达主题词
    Radar,
    /// 添加一个反算法关注主题词
    RadarAdd {
        topic: String,
    },
    /// 移除一个关注主题词
    RadarRemove {
        topic: String,
    },
    /// 按关注雷达巡检热榜命中项与主题视频
    RadarScan {
        #[arg(long)]
        topic: Option<String>,
    },
    /// 查看创作者中心登录状态（由本机谛听实时核验）
    CreatorStatus,
    /// 获取创作者中心扫码登录二维码（PNG base64）
    CreatorQr {
        #[arg(long, default_value_t = false)]
        force: bool,
    },
    /// 轮询创作者中心扫码登录结果
    CreatorPoll,
    /// 触发新设备二次验证短信发送
    Creator2faSms,
    /// 提交新设备二次验证短信码完成登录
    Creator2faVerify {
        code: String,
    },
    /// 退出创作者中心绑定并清除网桥会话
    CreatorLogout,
    /// 设置白泽拟回复评论的口吻人设
    CreatorPersona {
        persona: String,
    },
    /// 设置账号产品知识库（白泽答复粉丝的真实产品事实依据）
    CreatorBrandKb {
        kb: String,
    },
    /// 拉取已绑定抖音号最近发布的视频作品
    CreatorVideos {
        #[arg(long, default_value_t = 20)]
        count: usize,
    },
    /// 从创作者中心同步新评论到本地待审队列
    CommentsSync {
        #[arg(long, default_value = "")]
        item_id: String,
        #[arg(long, default_value_t = 30)]
        count: usize,
    },
    /// 列出本地评论值守队列（new | drafted | sent | ignored | all）
    CommentsList {
        #[arg(long, default_value = "all")]
        status: String,
    },
    /// 为单条评论保存白泽起草的待审回复（仅存草稿，绝不直接发送）
    CommentDraft {
        comment_id: String,
        #[arg(long)]
        reply: String,
        #[arg(long, default_value = "")]
        category: String,
    },
    /// 主人确认后正式发送评论回复
    CommentSend {
        comment_id: String,
        #[arg(long)]
        reply: Option<String>,
    },
    /// 忽略该条评论（移出待审）
    CommentIgnore {
        comment_id: String,
    },
    /// 查看待确认视频投稿队列与本机可发布 MP4 列表
    PublishList,
    /// 准备一条待确认投稿卡片（默认存草稿，绝不直接发布）
    PublishPrepare {
        #[arg(long)]
        video: String,
        #[arg(long)]
        title: String,
        #[arg(long, default_value = "")]
        desc: String,
        #[arg(long, default_value = "")]
        tags: String,
        #[arg(long, default_value = "draft")]
        mode: String,
    },
    /// 更新一条待确认投稿卡片的标题/文案/标签/模式
    PublishUpdate {
        id: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        desc: Option<String>,
        #[arg(long)]
        tags: Option<String>,
        #[arg(long)]
        mode: Option<String>,
    },
    /// 主人确认后将视频流式上传至抖音创作者中心（存草稿或发布）
    PublishSubmit {
        id: String,
        #[arg(long)]
        mode: Option<String>,
    },
    /// 取消/移除待确认投稿卡片
    PublishCancel {
        id: String,
    },
    /// 配置定时自动回复评论开关、分层策略、节流上限与微信提醒模式
    AutoConfig {
        #[arg(long)]
        enabled: Option<bool>,
        #[arg(long)]
        mode: Option<String>,
        #[arg(long)]
        max_per_run: Option<usize>,
        #[arg(long)]
        daily_limit: Option<usize>,
        #[arg(long)]
        notify: Option<String>,
    },
    /// 执行一轮自动评论巡检、白泽智能分流与防风控自动回复（供 crond 每 15 分钟或手动触发）
    AutoRun {
        #[arg(long, default_value_t = false)]
        force: bool,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
    /// 同步抖音 1 对 1 好友私信到建木（自动过滤群聊；对 proxy 模式好友可选自动代回）
    DmSync {
        #[arg(long, default_value_t = false)]
        auto_reply: bool,
    },
    /// 从建木向指定抖音好友发送 1 对 1 私信文字消息
    DmSend {
        uid: String,
        text: String,
    },
}

fn run() -> Result<serde_json::Value> {
    let cli = Cli::parse();
    let home = baize_common::home_dir();

    match cli.cmd {
        Cmd::Overview => Ok(overview_json(&home)),
        Cmd::Trending { limit, filter } => Ok(serde_json::to_value(get_trending(&home, limit, &filter)?)?),
        Cmd::Search { query, limit } => {
            let cards = search_videos(&query, limit)?;
            Ok(json!({ "query": query, "count": cards.len(), "items": cards }))
        }
        Cmd::Parse {
            input,
            download,
            transcribe,
        } => Ok(serde_json::to_value(parse_and_save(&home, &input, download, transcribe)?)?),
        Cmd::Download { aweme_id } => Ok(serde_json::to_value(download_library_card(&home, &aweme_id)?)?),
        Cmd::Transcribe { aweme_id } => Ok(serde_json::to_value(transcribe_library_card(&home, &aweme_id)?)?),
        Cmd::Library { limit } => {
            let items = list_cards(&home, limit);
            Ok(json!({ "count": items.len(), "items": items }))
        }
        Cmd::Show { aweme_id } => Ok(serde_json::to_value(load_card(&home, &aweme_id)?)?),
        Cmd::Delete { aweme_id } => {
            remove_library_card(&home, &aweme_id)?;
            Ok(json!({ "deleted": aweme_id }))
        }
        Cmd::SaveBreakdown {
            aweme_id,
            hook,
            markdown,
            pushed_gzh,
        } => {
            let card = save_card_breakdown(&home, &aweme_id, &hook, &markdown, pushed_gzh.as_deref())?;
            Ok(serde_json::to_value(card)?)
        }
        Cmd::Radar => Ok(serde_json::to_value(load_radar(&home))?),
        Cmd::RadarAdd { topic } => Ok(serde_json::to_value(radar_add(&home, &topic)?)?),
        Cmd::RadarRemove { topic } => Ok(serde_json::to_value(radar_remove(&home, &topic)?)?),
        Cmd::RadarScan { topic } => Ok(serde_json::to_value(scan_radar(&home, topic.as_deref())?)?),
        Cmd::CreatorStatus => Ok(serde_json::to_value(creator_status(&home)?)?),
        Cmd::CreatorQr { force } => creator_qr(&home, force),
        Cmd::CreatorPoll => creator_poll(&home),
        Cmd::Creator2faSms => creator_2fa_sms(&home),
        Cmd::Creator2faVerify { code } => creator_2fa_verify(&home, &code),
        Cmd::CreatorLogout => Ok(serde_json::to_value(creator_logout(&home)?)?),
        Cmd::CreatorPersona { persona } => Ok(serde_json::to_value(creator_set_persona(&home, &persona)?)?),
        Cmd::CreatorBrandKb { kb } => Ok(serde_json::to_value(creator_set_brand_kb(&home, &kb)?)?),
        Cmd::CreatorVideos { count } => creator_videos(&home, count),
        Cmd::CommentsSync { item_id, count } => sync_comments(&home, &item_id, count),
        Cmd::CommentsList { status } => {
            let st_filter = status.trim().to_ascii_lowercase();
            let creator = load_creator_state(&home);
            let all = load_comment_queue(&home);
            let items: Vec<_> = if st_filter.is_empty() || st_filter == "all" {
                all
            } else if st_filter == "pending" {
                all.into_iter()
                    .filter(|c| c.status == "new" || c.status == "drafted")
                    .collect()
            } else {
                all.into_iter().filter(|c| c.status == st_filter).collect()
            };
            Ok(json!({
                "count": items.len(),
                "account_context": {
                    "nickname": creator.nickname,
                    "douyin_id": creator.douyin_id,
                    "signature": creator.signature,
                    "reply_persona": creator.reply_persona,
                    "brand_kb": effective_brand_kb(&home, &creator),
                    "kb_source": "/home/knowledge/brand-*.md + /home/research/brand/",
                },
                "comments": items,
            }))
        }
        Cmd::CommentDraft {
            comment_id,
            reply,
            category,
        } => Ok(serde_json::to_value(draft_comment_reply(
            &home,
            &comment_id,
            &reply,
            &category,
        )?)?),
        Cmd::CommentSend { comment_id, reply } => Ok(serde_json::to_value(
            approve_and_send_comment(&home, &comment_id, reply.as_deref())?,
        )?),
        Cmd::CommentIgnore { comment_id } => {
            Ok(serde_json::to_value(ignore_comment(&home, &comment_id)?)?)
        }
        Cmd::PublishList => Ok(creator_overview_json(&home)),
        Cmd::PublishPrepare {
            video,
            title,
            desc,
            tags,
            mode,
        } => {
            let tag_vec = if tags.trim().is_empty() {
                Vec::new()
            } else {
                vec![tags]
            };
            Ok(serde_json::to_value(prepare_publish_task(
                &home, &video, &title, &desc, &tag_vec, &mode,
            )?)?)
        }
        Cmd::PublishUpdate {
            id,
            title,
            desc,
            tags,
            mode,
        } => {
            let tag_vec = tags.map(|t| vec![t]);
            Ok(serde_json::to_value(update_publish_task(
                &home,
                &id,
                title.as_deref(),
                desc.as_deref(),
                tag_vec.as_deref(),
                mode.as_deref(),
            )?)?)
        }
        Cmd::PublishSubmit { id, mode } => {
            Ok(serde_json::to_value(submit_publish_task(&home, &id, mode.as_deref())?)?)
        }
        Cmd::PublishCancel { id } => {
            cancel_publish_task(&home, &id)?;
            Ok(json!({ "cancelled": id }))
        }
        Cmd::AutoConfig {
            enabled,
            mode,
            max_per_run,
            daily_limit,
            notify,
        } => Ok(serde_json::to_value(set_auto_reply_config(
            &home,
            enabled,
            mode.as_deref(),
            max_per_run,
            daily_limit,
            notify.as_deref(),
        )?)?),
        Cmd::AutoRun { force, dry_run } => {
            let res = run_auto_reply(&home, force, dry_run);
            // Best-effort Douyin 1-on-1 DM sync into 建木 (non-fatal to comment auto-reply)
            let _ = aginx_dy::dm::sync_dms(&home, !dry_run);
            res
        }
        Cmd::DmSync { auto_reply } => Ok(serde_json::to_value(aginx_dy::dm::sync_dms(
            &home, auto_reply,
        )?)?),
        Cmd::DmSend { uid, text } => aginx_dy::dm::send_dm(&home, &uid, &text),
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
