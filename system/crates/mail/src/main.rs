//! `aginx-mail` CLI — JSON-envelope email authorization, IMAP/SMTP reader/sender, and outbox drafts.

use std::io::Read;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use serde_json::json;

use aginx_mail::providers::SendPolicy;
use aginx_mail::store::{
    list_accounts, list_drafts, remove_account, update_proxy, update_send_policy,
};
use aginx_mail::{
    approve_draft, authorize_account, list_inbox, overview_json, read_email, reject_draft,
    search_inbox, send_email_full, verify_existing_account, AuthRequest,
};

#[derive(Parser)]
#[command(name = "aginx-mail", about = "白泽多邮箱授权与 IMAP/SMTP 工具")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 列出支持的邮箱服务商预设（QQ 邮箱 / 腾讯企业邮 / 163 / 126 / Gmail / Outlook / 自定义）
    Providers,
    /// 列出已授权邮箱账号与待确认草稿（绝不打印授权码）
    Accounts,
    /// 授权并连通校验一个邮箱账号（授权码从 stdin 或环境变量 BAIZE_MAIL_AUTH_CODE 读入）
    Auth {
        #[arg(long, default_value = "qq")]
        provider: String,
        #[arg(long)]
        email: String,
        #[arg(long, default_value = "")]
        label: String,
        #[arg(long, default_value = "confirm")]
        policy: String,
        #[arg(long, default_value = "")]
        imap_host: String,
        #[arg(long, default_value_t = 0)]
        imap_port: u16,
        #[arg(long, default_value = "")]
        smtp_host: String,
        #[arg(long, default_value_t = 0)]
        smtp_port: u16,
        #[arg(long, default_value_t = false)]
        smtp_starttls: bool,
        /// 账号级代理（如 socks5h://127.0.0.1:8800 或 direct；留空按服务商预设）
        #[arg(long, default_value = "")]
        proxy: String,
        /// 从 stdin 读取 16 位授权码（避免泄露到进程命令行）
        #[arg(long, default_value_t = false)]
        code_stdin: bool,
        #[arg(long, default_value_t = false)]
        skip_verify: bool,
    },
    /// 重新验证已有账号的 IMAP + SMTP 授权状态
    Verify {
        #[arg(default_value = "")]
        account: String,
    },
    /// 切换账号发信权限档位（confirm | auto | read_only）
    Policy {
        account: String,
        policy: String,
    },
    /// 绑定或取消账号专属代理（socks5h://127.0.0.1:8800 | http://... | direct）
    Proxy {
        account: String,
        proxy: String,
    },
    /// 吊销并移除本机邮箱授权与凭证
    Remove {
        account: String,
    },
    /// 拉取收件箱最近邮件列表
    Inbox {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long, default_value = "INBOX")]
        folder: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// 按关键词搜索收件箱邮件
    Search {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long, default_value = "INBOX")]
        folder: String,
        #[arg(long)]
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// 读取单封邮件全文与附件（可选自动保存附件到 /home/files/）
    Read {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long, default_value = "INBOX")]
        folder: String,
        #[arg(long)]
        uid: u32,
        #[arg(long, default_value_t = false)]
        save_attachments: bool,
    },
    /// 发信或入队待确认草稿（--from-agent 强制遵守账号权限边界）
    Send {
        #[arg(long, default_value = "")]
        account: String,
        #[arg(long)]
        to: String,
        #[arg(long, default_value = "")]
        cc: String,
        #[arg(long)]
        subject: String,
        #[arg(long)]
        body: String,
        #[arg(long, default_value = "")]
        in_reply_to: String,
        #[arg(long = "attach")]
        attachments: Vec<String>,
        #[arg(long, default_value_t = false)]
        from_agent: bool,
    },
    /// 查看待确认发件草稿列表
    Drafts {
        #[arg(long, default_value_t = false)]
        all: bool,
    },
    /// 审批并发送一条待确认草稿
    Approve { draft_id: String },
    /// 取消一条待确认草稿
    Reject { draft_id: String },
}

fn run() -> Result<serde_json::Value> {
    let cli = Cli::parse();
    let home = baize_common::home_dir();
    match cli.cmd {
        Cmd::Providers => Ok(overview_json(&home)),
        Cmd::Accounts => Ok(json!({
            "accounts": list_accounts(&home),
            "pending_drafts": list_drafts(&home, true),
        })),
        Cmd::Auth {
            provider,
            email,
            label,
            policy,
            imap_host,
            imap_port,
            smtp_host,
            smtp_port,
            smtp_starttls,
            proxy,
            code_stdin,
            skip_verify,
        } => {
            let send_policy = SendPolicy::parse(&policy)
                .ok_or_else(|| anyhow::anyhow!("未知权限档位：{policy}（可选 confirm / auto / read_only）"))?;
            let auth_code = if code_stdin {
                let mut s = String::new();
                std::io::stdin().read_to_string(&mut s)?;
                s
            } else if let Ok(v) = std::env::var("BAIZE_MAIL_AUTH_CODE")
                && !v.trim().is_empty()
            {
                v
            } else {
                bail!("请通过 --code-stdin 或环境变量 BAIZE_MAIL_AUTH_CODE 提供授权码");
            };
            let rep = authorize_account(
                &home,
                AuthRequest {
                    provider,
                    email,
                    auth_code,
                    label,
                    imap_host,
                    imap_port,
                    smtp_host,
                    smtp_port,
                    smtp_starttls,
                    proxy,
                    send_policy,
                    skip_verify,
                },
            )?;
            Ok(serde_json::to_value(rep)?)
        }
        Cmd::Verify { account } => Ok(serde_json::to_value(verify_existing_account(&home, &account)?)?),
        Cmd::Policy { account, policy } => {
            let p = SendPolicy::parse(&policy)
                .ok_or_else(|| anyhow::anyhow!("未知权限档位：{policy}"))?;
            Ok(serde_json::to_value(update_send_policy(&home, &account, p)?)?)
        }
        Cmd::Proxy { account, proxy } => {
            Ok(serde_json::to_value(update_proxy(&home, &account, &proxy)?)?)
        }
        Cmd::Remove { account } => Ok(serde_json::to_value(remove_account(&home, &account)?)?),
        Cmd::Inbox {
            account,
            folder,
            limit,
        } => {
            let (acc, total, items) = list_inbox(&home, &account, &folder, limit)?;
            Ok(json!({
                "account": acc,
                "folder": folder,
                "total": total,
                "messages": items,
            }))
        }
        Cmd::Search {
            account,
            folder,
            query,
            limit,
        } => {
            let (acc, items) = search_inbox(&home, &account, &folder, &query, limit)?;
            Ok(json!({
                "account": acc,
                "folder": folder,
                "query": query,
                "messages": items,
            }))
        }
        Cmd::Read {
            account,
            folder,
            uid,
            save_attachments,
        } => Ok(serde_json::to_value(read_email(
            &home,
            &account,
            &folder,
            uid,
            save_attachments,
        )?)?),
        Cmd::Send {
            account,
            to,
            cc,
            subject,
            body,
            in_reply_to,
            attachments,
            from_agent,
        } => Ok(serde_json::to_value(send_email_full(
            &home,
            &account,
            &to,
            &cc,
            &subject,
            &body,
            &in_reply_to,
            &attachments,
            from_agent,
        )?)?),
        Cmd::Drafts { all } => Ok(json!({ "drafts": list_drafts(&home, !all) })),
        Cmd::Approve { draft_id } => Ok(serde_json::to_value(approve_draft(&home, &draft_id)?)?),
        Cmd::Reject { draft_id } => Ok(serde_json::to_value(reject_draft(&home, &draft_id)?)?),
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
