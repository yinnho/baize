use std::fs;
use std::time::Duration;

use aginx_agent::brain::BrainConfig;
use aginx_agent::serve::{run_server, UdsClient};
use aginx_agent::shell::{parse_shell_input, render_banner, LocalCommand, ShellOptions};
use aginx_agent::ui::UiConfig;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Positive: valid `/home/ui/{theme,actions,widgets}` load cleanly with zero fallback.
#[test]
fn ui_config_loads_theme_actions_and_widgets() {
    let tmp = TempDir::new().unwrap();
    let ui_dir = tmp.path().join("ui");
    fs::create_dir_all(ui_dir.join("widgets")).unwrap();

    fs::write(
        ui_dir.join("theme.toml"),
        "mode = \"dark\"\naccent = \"#22c55e\"\ntitle = \"我的白泽\"\ngreeting = \"早安\"\npersona_label = \"小白\"\n",
    )
    .unwrap();
    fs::write(
        ui_dir.join("actions.toml"),
        "[[action]]\nkey = \"brief\"\nlabel = \"看晨报\"\nprompt = \"请给我今天的晨报摘要\"\n",
    )
    .unwrap();
    fs::write(
        ui_dir.join("widgets/01-status.toml"),
        "title = \"今日概览\"\nsubtitle = \"自动刷新\"\ncontent = \"微信在线\\n草稿 2 篇\"\n",
    )
    .unwrap();

    let cfg = UiConfig::load(tmp.path());
    assert!(!cfg.fell_back);
    assert!(cfg.warnings.is_empty());
    assert_eq!(cfg.theme.title, "我的白泽");
    assert_eq!(cfg.theme.accent, "#22c55e");
    assert_eq!(cfg.actions.len(), 1);
    assert_eq!(cfg.widgets.len(), 1);
    assert_eq!(cfg.widgets[0].title, "今日概览");
    assert!(cfg.ansi_accent().contains("34;197;94"));

    // Custom shortcut resolution
    assert_eq!(
        parse_shell_input("/brief", &cfg),
        LocalCommand::ActionPrompt {
            label: "看晨报".into(),
            prompt: "请给我今天的晨报摘要".into(),
        }
    );
    assert_eq!(parse_shell_input("/status", &cfg), LocalCommand::Status);
    assert_eq!(parse_shell_input("/quit", &cfg), LocalCommand::Quit);

    let banner = render_banner(
        &cfg,
        &ShellOptions {
            home_dir: tmp.path().to_path_buf(),
            agent_id: "system".into(),
            conv_key: "terminal".into(),
            socket_path: None,
        },
        "local",
    );
    assert!(banner.contains("我的白泽"));
    assert!(banner.contains("今日概览"));
    assert!(banner.contains("/brief 看晨报"));
}

/// Negative: malformed `/home/ui/theme.toml` & `actions.toml` must NEVER crash;
/// must trigger Safe Shell fallback with warnings and valid default theme.
#[test]
fn ui_config_malformed_files_fall_back_safely() {
    let tmp = TempDir::new().unwrap();
    let ui_dir = tmp.path().join("ui");
    fs::create_dir_all(&ui_dir).unwrap();
    fs::write(ui_dir.join("theme.toml"), "mode = [unclosed").unwrap();
    fs::write(ui_dir.join("actions.toml"), "[[action\nbroken").unwrap();

    let cfg = UiConfig::load(tmp.path());
    assert!(cfg.fell_back);
    assert_eq!(cfg.warnings.len(), 2);
    // Default theme remains intact
    assert_eq!(cfg.theme.title, "baize · 白泽");
    assert!(cfg.actions.is_empty());
}

/// End-to-end positive test: `aginx-agent serve` streams real-time chunks over UDS to `UdsClient`.
#[tokio::test]
async fn uds_daemon_streams_events_to_terminal_client() {
    // 1. Mock aginxbrain SSE server
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let brain_addr = listener.local_addr().unwrap();
    let brain_server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = vec![0u8; 8192];
        let _ = sock.read(&mut buf).await.unwrap();
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"你好，\"},\"finish_reason\":null}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"我是白泽。\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        sock.write_all(resp.as_bytes()).await.unwrap();
        sock.shutdown().await.unwrap();
    });

    // 2. Start UDS daemon
    let tmp = TempDir::new().unwrap();
    let sock_path = tmp.path().join("agent.sock");
    let sock_for_srv = sock_path.clone();
    let home_for_srv = tmp.path().to_path_buf();
    let srv_handle = tokio::spawn(async move {
        let _ = run_server(
            &sock_for_srv,
            home_for_srv,
            BrainConfig {
                base_url: format!("http://{brain_addr}"),
                api_key: "test".into(),
                model: "auto".into(),
                connect_timeout: Duration::from_secs(5),
                first_token_timeout: Duration::from_secs(5),
                frame_timeout: Duration::from_secs(5),
            },
        )
        .await;
    });

    // Wait briefly for UDS socket to bind
    for _ in 0..40 {
        if sock_path.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    // 3. Connect Terminal Shell UdsClient
    let mut client = UdsClient::connect(&sock_path).await.unwrap();
    let init = client.initialize().await.unwrap();
    assert_eq!(init["name"], "aginx-agent");

    let mut chunks = Vec::new();
    let summary = client
        .prompt("system", "term-test", "打个招呼", |ev| {
            if ev.get("event").and_then(|e| e.as_str()) == Some("chunk") {
                if let Some(t) = ev.get("text").and_then(|x| x.as_str()) {
                    chunks.push(t.to_string());
                }
            }
        })
        .await
        .unwrap();

    assert_eq!(chunks, vec!["你好，", "我是白泽。"]);
    assert_eq!(summary.reply, "你好，我是白泽。");
    assert_eq!(summary.steps, 1);

    srv_handle.abort();
    brain_server.await.unwrap();
}
