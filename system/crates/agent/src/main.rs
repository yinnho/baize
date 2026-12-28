use std::io::Write;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use aginx_agent::brain::{BrainClient, BrainConfig};
use aginx_agent::evolve::EvolveEngine;
use aginx_agent::harness::HarnessManager;
use aginx_agent::loop_runner::{run_turn, AgentEvent};
use aginx_agent::research::{PreemptSignal, ResearchEngine};
use aginx_agent::serve::{run_server, DEFAULT_SOCKET_PATH};
use aginx_agent::session::{count_quality_records, SessionStore};
use aginx_agent::shell::{run_terminal_shell, ShellOptions};
use aginx_agent::workspace::Workspace;

#[derive(Parser)]
#[command(name = "aginx-agent", about = "L1 系统原生 Agent 内核")]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 单发执行一轮对话与工具闭环（供终端、夜巡、cron 调用）
    Run {
        #[arg(long, default_value = "system")]
        agent: String,
        #[arg(long, default_value = "cli")]
        conv: String,
        #[arg(long)]
        home: Option<PathBuf>,
        /// 提示词正文
        prompt: String,
    },
    /// 交互式终端壳（L3 Terminal Shell：支持 /home/ui/ 主题、卡片、快捷动作与热重载）
    Chat {
        #[arg(long, default_value = "system")]
        agent: String,
        #[arg(long, default_value = "terminal")]
        conv: String,
        #[arg(long)]
        home: Option<PathBuf>,
        /// 优先连接的 UDS 守护路径（不可达时自动回落本进程直连）
        #[arg(long, default_value = DEFAULT_SOCKET_PATH)]
        socket: PathBuf,
    },
    /// 常驻 UDS 守护进程（统一服务 Phone Shell / Terminal Shell / Channels）
    Serve {
        #[arg(long, default_value = DEFAULT_SOCKET_PATH)]
        socket: PathBuf,
        #[arg(long)]
        home: Option<PathBuf>,
    },
    /// 探索态：按 /home/research/ 课题议程与 knowledge gap 自主研究（受独立日预算闸约束）
    Research {
        #[arg(long)]
        home: Option<PathBuf>,
        #[arg(long)]
        topic: Option<String>,
        #[arg(long, default_value_t = 1)]
        rounds: u64,
    },
    /// 进化态：基于 ruling 考卷与 judge != synth 独立评审迭代优化 /home Harness 树
    Evolve {
        #[arg(long)]
        home: Option<PathBuf>,
        /// 真正落盘并打快照（默认 dry-run，仅评估不改盘）
        #[arg(long)]
        apply: bool,
    },
    /// 为当前 /home Harness 白名单打不可变快照
    Snapshot {
        #[arg(long)]
        home: Option<PathBuf>,
        #[arg(long, default_value = "manual snapshot")]
        reason: String,
    },
    /// 列出 Harness 快照链与当前指针
    Snapshots {
        #[arg(long)]
        home: Option<PathBuf>,
    },
    /// 回滚 /home Harness 文件树到父代快照或指定快照
    Rollback {
        #[arg(long)]
        home: Option<PathBuf>,
        #[arg(long)]
        to: Option<String>,
    },
    /// 自检：检查 /home 人格根、Harness 快照、hwd 硬件能力画像与 aginxbrain 配置
    Doctor {
        #[arg(long)]
        home: Option<PathBuf>,
    },
    /// 主动感知与微信轻提醒大脑（整合邮箱/抖音/公众号/热榜雷达，按三档注意力纪律通过 iLink 微信拍主人）
    Pulse {
        #[arg(long)]
        home: Option<PathBuf>,
        /// auto | urgent | morning | evening
        #[arg(long, default_value = "auto")]
        mode: String,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
        #[arg(long, default_value_t = false)]
        force: bool,
    },
    /// 配置主动提醒总开关、免打扰时段与每日上限
    PulseConfig {
        #[arg(long)]
        home: Option<PathBuf>,
        #[arg(long)]
        enabled: Option<bool>,
        #[arg(long)]
        quiet_start: Option<u8>,
        #[arg(long)]
        quiet_end: Option<u8>,
        #[arg(long)]
        max_daily: Option<usize>,
    },
    /// 查看白泽主动大脑状态、免打扰配置与当前有效微信建议卡
    PulseStatus {
        #[arg(long)]
        home: Option<PathBuf>,
    },
}

fn resolve_home(explicit: Option<PathBuf>) -> PathBuf {
    if let Some(p) = explicit {
        return p;
    }
    if let Ok(v) = std::env::var("BAIZE_HOME")
        && !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    if let Ok(v) = std::env::var("AGINX_HOME")
        && !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    PathBuf::from("/home")
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();
    match cli.cmd {
        Command::Run {
            agent,
            conv,
            home,
            prompt,
        } => {
            let home_dir = resolve_home(home);
            let ws = Workspace::load(&home_dir, &agent);
            let mut session = SessionStore::open(&home_dir, &agent, &conv)?;
            let brain = BrainClient::new(BrainConfig::from_env())?;
            let res = run_turn(&brain, &ws, &mut session, &prompt, |ev| match ev {
                AgentEvent::Chunk { text } => {
                    print!("{text}");
                    let _ = std::io::stdout().flush();
                }
                AgentEvent::ToolStatus { name, status } => {
                    eprintln!("[tool:{name}] {status}");
                }
                AgentEvent::UiReload => {
                    eprintln!("[ui] reload signaled");
                }
                AgentEvent::Done { .. } => {}
            })
            .await?;
            if !res.reply.ends_with('\n') {
                println!();
            }
        }
        Command::Chat {
            agent,
            conv,
            home,
            socket,
        } => {
            let home_dir = resolve_home(home);
            run_terminal_shell(ShellOptions {
                home_dir,
                agent_id: agent,
                conv_key: conv,
                socket_path: Some(socket),
            })
            .await?;
        }
        Command::Serve { socket, home } => {
            let home_dir = resolve_home(home);
            run_server(&socket, home_dir, BrainConfig::from_env()).await?;
        }
        Command::Research {
            home,
            topic,
            rounds,
        } => {
            let home_dir = resolve_home(home);
            let ws = Workspace::load(&home_dir, "system");
            let brain = BrainClient::new(BrainConfig::from_env())?;
            let preempt = PreemptSignal::new();
            let rep = ResearchEngine::run_rounds(
                &brain,
                &ws,
                &preempt,
                topic.as_deref(),
                rounds,
            )
            .await?;
            println!(
                "research: stop={:?} rounds={} notes={} budget={}/{}",
                rep.stop,
                rep.rounds_executed,
                rep.notes_written,
                rep.budget_used_today,
                rep.budget_limit
            );
        }
        Command::Evolve { home, apply } => {
            let home_dir = resolve_home(home);
            let ws = Workspace::load(&home_dir, "system");
            let brain = BrainClient::new(BrainConfig::from_env())?;
            let rep = EvolveEngine::run_cycle(&brain, &ws, apply).await?;
            println!(
                "evolve: outcome={:?} rulings={} detail={}",
                rep.outcome, rep.rulings_evaluated, rep.detail
            );
            if let Some(snap) = rep.snapshot {
                println!("evolve: adopted snapshot {}", snap.id);
            }
        }
        Command::Snapshot { home, reason } => {
            let home_dir = resolve_home(home);
            let meta = HarnessManager::snapshot(&home_dir, &reason)?;
            println!(
                "snapshot: {} ({} files, parent={:?}, reason={})",
                meta.id,
                meta.files.len(),
                meta.parent_id,
                meta.reason
            );
        }
        Command::Snapshots { home } => {
            let home_dir = resolve_home(home);
            let cur = HarnessManager::current_snapshot_id(&home_dir);
            let snaps = HarnessManager::list_snapshots(&home_dir);
            if snaps.is_empty() {
                println!("(no harness snapshots)");
            } else {
                for s in snaps {
                    let mark = if cur.as_deref() == Some(s.id.as_str()) {
                        "*"
                    } else {
                        " "
                    };
                    println!(
                        "{mark} {}  files={}  parent={}  reason={}",
                        s.id,
                        s.files.len(),
                        s.parent_id.as_deref().unwrap_or("-"),
                        s.reason
                    );
                }
            }
        }
        Command::Rollback { home, to } => {
            let home_dir = resolve_home(home);
            let meta = HarnessManager::rollback(&home_dir, to.as_deref())?;
            println!(
                "rollback: restored {} ({} files, reason={})",
                meta.id,
                meta.files.len(),
                meta.reason
            );
        }
        Command::Doctor { home } => {
            let home_dir = resolve_home(home);
            let brain_cfg = BrainConfig::from_env();
            let cur_snap = HarnessManager::current_snapshot_id(&home_dir)
                .unwrap_or_else(|| "none".to_string());
            let quality_n = count_quality_records(&home_dir);
            println!("home: {} (exists={})", home_dir.display(), home_dir.exists());
            println!("harness: snapshot={cur_snap}, quality_records={quality_n}");
            println!(
                "brain: {} (model={}, api_key_set={})",
                brain_cfg.base_url,
                brain_cfg.model,
                !brain_cfg.api_key.is_empty()
            );
            match hwd::from_path(&hwd::default_path()) {
                Ok(dev) => {
                    let c = dev.capabilities();
                    println!(
                        "hwd: {} -> shell={} profile={} (display={} touch={} audio={} camera={} battery={})",
                        dev.device.name,
                        c.shell_mode.as_str(),
                        c.shell_mode.profile_name(),
                        c.has_display,
                        c.has_touch,
                        c.has_audio,
                        c.has_camera,
                        c.has_battery
                    );
                }
                Err(e) => {
                    println!("hwd: unavailable ({e}) -> default shell=terminal profile=box");
                }
            }
        }
        Command::Pulse {
            home,
            mode,
            dry_run,
            force,
        } => {
            let home_dir = resolve_home(home);
            let brain_opt = if mode.eq_ignore_ascii_case("urgent") {
                None
            } else {
                BrainClient::new(BrainConfig::from_env()).ok()
            };
            let out = aginx_agent::pulse::run_pulse(
                &home_dir,
                brain_opt.as_ref(),
                &mode,
                dry_run,
                force,
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        Command::PulseConfig {
            home,
            enabled,
            quiet_start,
            quiet_end,
            max_daily,
        } => {
            let home_dir = resolve_home(home);
            let cfg = aginx_agent::pulse::set_pulse_config(
                &home_dir,
                enabled,
                quiet_start,
                quiet_end,
                max_daily,
            )?;
            println!("{}", serde_json::to_string_pretty(&cfg)?);
        }
        Command::PulseStatus { home } => {
            let home_dir = resolve_home(home);
            let cfg = aginx_agent::pulse::load_pulse_config(&home_dir);
            let st = aginx_agent::pulse::load_pulse_state(&home_dir);
            let card = aginx_agent::pulse::format_active_pulse_for_prompt(&home_dir);
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "config": cfg,
                    "state": st,
                    "active_card_prompt": card,
                }))?
            );
        }
    }
    Ok(())
}
