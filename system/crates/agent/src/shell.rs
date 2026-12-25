//! L3 Terminal Shell (`aginx-agent chat`) — Omarchy-style interactive terminal.
//!
//! Connects to `aginx-agent serve` over UDS when available, or seamlessly runs
//! in-process against `BrainClient` + `SessionStore` on standalone hosts.
//! Reads `/home/ui/{theme.toml, actions.toml, widgets/*.toml}` and hot-reloads
//! immediately whenever the Agent emits `ui_reload`.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;
use chrono::Utc;

use crate::brain::{BrainClient, BrainConfig};
use crate::loop_runner::{run_turn, AgentEvent};
use crate::serve::UdsClient;
use crate::session::SessionStore;
use crate::ui::UiConfig;
use crate::workspace::Workspace;

const ANSI_RESET: &str = "\x1b[0m";
const ANSI_DIM: &str = "\x1b[2m";
const ANSI_BOLD: &str = "\x1b[1m";
const ANSI_YELLOW: &str = "\x1b[33m";

#[derive(Debug, Clone)]
pub struct ShellOptions {
    pub home_dir: PathBuf,
    pub agent_id: String,
    pub conv_key: String,
    pub socket_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalCommand {
    Help,
    Status,
    Ui,
    Clear,
    Quit,
    ActionPrompt { label: String, prompt: String },
    Message(String),
}

/// Parse user input into a built-in shell command, a custom `/home/ui/actions.toml`
/// shortcut, or a normal prompt message.
pub fn parse_shell_input(input: &str, ui: &UiConfig) -> LocalCommand {
    let trimmed = input.trim();
    match trimmed {
        "/help" | "/?" => LocalCommand::Help,
        "/status" => LocalCommand::Status,
        "/ui" => LocalCommand::Ui,
        "/clear" | "/new" => LocalCommand::Clear,
        "/quit" | "/exit" | "/q" => LocalCommand::Quit,
        s if s.starts_with('/') => {
            if let Some(act) = ui.find_action(s) {
                LocalCommand::ActionPrompt {
                    label: act.label.clone(),
                    prompt: act.prompt.clone(),
                }
            } else {
                LocalCommand::Message(trimmed.to_string())
            }
        }
        _ => LocalCommand::Message(trimmed.to_string()),
    }
}

pub fn render_banner(ui: &UiConfig, opts: &ShellOptions, transport_label: &str) -> String {
    let accent = ui.ansi_accent();
    let hw_line = match hwd::from_path(&hwd::default_path()) {
        Ok(dev) => {
            let c = dev.capabilities();
            format!("{} ({})", dev.device.name, c.shell_mode.as_str())
        }
        Err(_) => "host (terminal)".to_string(),
    };

    let mut out = String::new();
    out.push_str(&format!(
        "\n{accent}{ANSI_BOLD}╭─ {} ─╮{ANSI_RESET}\n",
        ui.theme.title
    ));
    out.push_str(&format!(
        "{ANSI_DIM}  hardware: {hw_line} · agent: {} · conv: {} · link: {transport_label}{ANSI_RESET}\n",
        opts.agent_id, opts.conv_key
    ));

    if ui.fell_back {
        for w in &ui.warnings {
            out.push_str(&format!("{ANSI_YELLOW}  [safe-shell] {w}{ANSI_RESET}\n"));
        }
    }

    if !ui.widgets.is_empty() {
        out.push('\n');
        for w in &ui.widgets {
            out.push_str(&format!("{accent}  ▪ {}{ANSI_RESET}", w.title));
            if let Some(sub) = &w.subtitle {
                out.push_str(&format!(" {ANSI_DIM}({sub}){ANSI_RESET}"));
            }
            out.push('\n');
            if !w.content.trim().is_empty() {
                for line in w.content.trim().lines().take(3) {
                    out.push_str(&format!("    {line}\n"));
                }
            }
        }
    }

    if !ui.actions.is_empty() {
        let keys: Vec<String> = ui
            .actions
            .iter()
            .map(|a| format!("/{} {}", a.key, a.label))
            .collect();
        out.push_str(&format!(
            "\n{ANSI_DIM}  shortcuts: {}{ANSI_RESET}\n",
            keys.join(" · ")
        ));
    }

    out.push_str(&format!(
        "{ANSI_DIM}  commands: /status · /ui · /clear · /help · /quit{ANSI_RESET}\n"
    ));
    out.push_str(&format!("\n  {}\n\n", ui.theme.greeting));
    out
}

pub fn render_status(opts: &ShellOptions, ui: &UiConfig, transport_label: &str) -> String {
    let brain_cfg = BrainConfig::from_env();
    let turns = SessionStore::open(&opts.home_dir, &opts.agent_id, &opts.conv_key)
        .map(|s| s.state().total_turns)
        .unwrap_or(0);
    format!(
        "status:\n  home:      {} (exists={})\n  agent:     {} (conv={}, turns={})\n  transport: {}\n  brain:     {} (model={}, api_key_set={})\n  ui:        theme={} ({}), widgets={}, actions={}, fallback={}\n",
        opts.home_dir.display(),
        opts.home_dir.exists(),
        opts.agent_id,
        opts.conv_key,
        turns,
        transport_label,
        brain_cfg.base_url,
        brain_cfg.model,
        !brain_cfg.api_key.is_empty(),
        ui.theme.mode,
        ui.theme.accent,
        ui.widgets.len(),
        ui.actions.len(),
        ui.fell_back
    )
}

pub fn render_help(ui: &UiConfig) -> String {
    let mut out = String::from(
        "内置命令:\n  /status   查看系统、会话、硬件与 /home/ui/ 状态\n  /ui       查看当前主题、卡片与快捷动作配置\n  /clear    开启新会话\n  /help     显示本帮助\n  /quit     退出终端\n",
    );
    if !ui.actions.is_empty() {
        out.push_str("\n自定义快捷动作 (/home/ui/actions.toml):\n");
        for a in &ui.actions {
            out.push_str(&format!("  /{:<10} {} → {}\n", a.key, a.label, a.prompt));
        }
    }
    out
}

enum Transport {
    Daemon(UdsClient),
    Local(BrainClient),
}

pub async fn run_terminal_shell(mut opts: ShellOptions) -> Result<()> {
    let mut ui = UiConfig::load(&opts.home_dir);

    let (mut transport, transport_label) = connect_transport(opts.socket_path.as_deref()).await?;
    print!("{}", render_banner(&ui, &opts, &transport_label));
    io::stdout().flush()?;

    let stdin = io::stdin();
    let mut line = String::new();

    loop {
        let accent = ui.ansi_accent();
        print!("{accent}❯{ANSI_RESET} ");
        io::stdout().flush()?;

        line.clear();
        let n = stdin.lock().read_line(&mut line)?;
        if n == 0 {
            println!();
            break;
        }
        let raw = line.trim();
        if raw.is_empty() {
            continue;
        }

        let prompt_to_send = match parse_shell_input(raw, &ui) {
            LocalCommand::Quit => break,
            LocalCommand::Help => {
                println!("{}", render_help(&ui));
                continue;
            }
            LocalCommand::Status => {
                println!("{}", render_status(&opts, &ui, &transport_label));
                continue;
            }
            LocalCommand::Ui => {
                println!(
                    "ui (/home/ui/):\n  title:    {}\n  theme:    mode={} accent={}\n  widgets:  {}\n  actions:  {}\n  fallback: {}\n",
                    ui.theme.title,
                    ui.theme.mode,
                    ui.theme.accent,
                    ui.widgets.len(),
                    ui.actions.len(),
                    ui.fell_back
                );
                continue;
            }
            LocalCommand::Clear => {
                opts.conv_key = format!("term-{}", Utc::now().format("%Y%m%d-%H%M%S"));
                println!("{ANSI_DIM}已切换新会话: {}{ANSI_RESET}", opts.conv_key);
                continue;
            }
            LocalCommand::ActionPrompt { label, prompt } => {
                println!("{ANSI_DIM}[shortcut] {label}{ANSI_RESET}");
                prompt
            }
            LocalCommand::Message(m) => m,
        };

        print!("{accent}{}:{ANSI_RESET} ", ui.theme.persona_label);
        io::stdout().flush()?;

        let mut reloaded = false;
        let mut printed_any = false;

        match &mut transport {
            Transport::Daemon(client) => {
                match client
                    .prompt(&opts.agent_id, &opts.conv_key, &prompt_to_send, |ev| {
                        match ev.get("event").and_then(|e| e.as_str()) {
                            Some("chunk") => {
                                if let Some(t) = ev.get("text").and_then(|x| x.as_str()) {
                                    print!("{t}");
                                    let _ = io::stdout().flush();
                                    printed_any = true;
                                }
                            }
                            Some("tool_status") => {
                                let name = ev.get("name").and_then(|x| x.as_str()).unwrap_or("");
                                let st = ev.get("status").and_then(|x| x.as_str()).unwrap_or("");
                                eprintln!("\n{ANSI_DIM}  [tool:{name}] {st}{ANSI_RESET}");
                            }
                            Some("ui_reload") => {
                                reloaded = true;
                            }
                            _ => {}
                        }
                    })
                    .await
                {
                    Ok(summary) => {
                        if !printed_any && !summary.reply.is_empty() {
                            print!("{}", summary.reply);
                        }
                        println!("\n");
                        if reloaded || summary.ui_reloaded {
                            ui = UiConfig::load(&opts.home_dir);
                            println!(
                                "{ANSI_DIM}↻ 已热重载 /home/ui/ ({}){ANSI_RESET}",
                                ui.theme.title
                            );
                            print!("{}", render_banner(&ui, &opts, &transport_label));
                        }
                    }
                    Err(e) => {
                        eprintln!("\n{ANSI_YELLOW}[error] {e}{ANSI_RESET}\n");
                    }
                }
            }
            Transport::Local(brain) => {
                let ws = Workspace::load(&opts.home_dir, &opts.agent_id);
                let mut session = SessionStore::open(&opts.home_dir, &opts.agent_id, &opts.conv_key)?;
                match run_turn(brain, &ws, &mut session, &prompt_to_send, |ev| match ev {
                    AgentEvent::Chunk { text } => {
                        print!("{text}");
                        let _ = io::stdout().flush();
                        printed_any = true;
                    }
                    AgentEvent::ToolStatus { name, status } => {
                        eprintln!("\n{ANSI_DIM}  [tool:{name}] {status}{ANSI_RESET}");
                    }
                    AgentEvent::UiReload => {
                        reloaded = true;
                    }
                    AgentEvent::Done { .. } => {}
                })
                .await
                {
                    Ok(res) => {
                        if !printed_any && !res.reply.is_empty() {
                            print!("{}", res.reply);
                        }
                        println!("\n");
                        if reloaded || res.ui_reloaded {
                            ui = UiConfig::load(&opts.home_dir);
                            println!(
                                "{ANSI_DIM}↻ 已热重载 /home/ui/ ({}){ANSI_RESET}",
                                ui.theme.title
                            );
                            print!("{}", render_banner(&ui, &opts, &transport_label));
                        }
                    }
                    Err(e) => {
                        eprintln!("\n{ANSI_YELLOW}[error] {e}{ANSI_RESET}\n");
                    }
                }
            }
        }
    }

    Ok(())
}

async fn connect_transport(socket_path: Option<&Path>) -> Result<(Transport, String)> {
    if let Some(p) = socket_path {
        if p.exists() {
            if let Ok(mut client) = UdsClient::connect(p).await {
                let _ = client.initialize().await;
                return Ok((Transport::Daemon(client), format!("uds:{}", p.display())));
            }
        }
    }
    let brain = BrainClient::new(BrainConfig::from_env())?;
    Ok((Transport::Local(brain), "local".to_string()))
}
