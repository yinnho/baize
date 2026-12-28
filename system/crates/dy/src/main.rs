//! `aginx-dy` CLI — JSON-envelope pure-Rust Douyin Assistant tool.

use anyhow::Result;
use clap::{Parser, Subcommand};
use serde_json::json;

use aginx_dy::api::search_videos;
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
