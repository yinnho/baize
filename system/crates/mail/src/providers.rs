//! Extensible email provider registry (QQ Mail first-class preset + 163/126/Gmail/Outlook/Custom).

use serde::{Deserialize, Serialize};

/// Authentication mechanism for an email account.
/// Currently `AuthCode` (IMAP/SMTP app authorization code) is active; `OAuth2` is reserved
/// for future XOAUTH2 providers without breaking stored account schemas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AuthKind {
    #[default]
    AuthCode,
    OAuth2,
}

/// Permission boundary for agent-initiated outbound mail (human-in-the-loop prompt-injection guard).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SendPolicy {
    /// Agent may read/search/save attachments freely; outbound sends queue a Pending Draft
    /// requiring explicit owner approval in the Phone Mail app (recommended default).
    #[default]
    Confirm,
    /// Agent may read, search, and send directly without manual confirmation.
    Auto,
    /// Read-only authorization: agent may read/search/save attachments; all agent sends blocked.
    ReadOnly,
}

impl SendPolicy {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "confirm" | "draft" | "ask" => Some(Self::Confirm),
            "auto" | "full" | "direct" => Some(Self::Auto),
            "readonly" | "read_only" | "read-only" => Some(Self::ReadOnly),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Confirm => "confirm",
            Self::Auto => "auto",
            Self::ReadOnly => "read_only",
        }
    }

    pub fn zh_label(&self) -> &'static str {
        match self {
            Self::Confirm => "发信需确认",
            Self::Auto => "全权限直发",
            Self::ReadOnly => "仅只读",
        }
    }
}

/// Static preset descriptor for a supported email provider.
#[derive(Debug, Clone, Serialize)]
pub struct MailProvider {
    pub id: &'static str,
    pub name: &'static str,
    pub short_name: &'static str,
    pub color: &'static str,
    pub domains: &'static [&'static str],
    pub imap_host: &'static str,
    pub imap_port: u16,
    pub smtp_host: &'static str,
    pub smtp_port: u16,
    pub smtp_starttls: bool,
    pub default_proxy: &'static str,
    pub auth_kind: AuthKind,
    pub code_hint: &'static str,
    pub setup_steps: &'static [&'static str],
}

pub const PROVIDERS: &[MailProvider] = &[
    MailProvider {
        id: "qq",
        name: "QQ 邮箱",
        short_name: "QQ",
        color: "#1E88E5",
        domains: &["qq.com", "foxmail.com", "vip.qq.com"],
        imap_host: "imap.qq.com",
        imap_port: 993,
        smtp_host: "smtp.qq.com",
        smtp_port: 465,
        smtp_starttls: false,
        default_proxy: "",
        auth_kind: AuthKind::AuthCode,
        code_hint: "16 位 QQ 邮箱专用授权码（非 QQ 登录密码）",
        setup_steps: &[
            "1. 电脑或手机浏览器登录网页版 mail.qq.com",
            "2. 进入「设置」→「账户」→ 找到「POP3/IMAP/SMTP服务」",
            "3. 开启「IMAP/SMTP服务」并按提示发短信或微信扫码验证",
            "4. 复制 16 位授权码填到下方（网页端可随时吊销）",
        ],
    },
    MailProvider {
        id: "qq_exmail",
        name: "腾讯企业邮",
        short_name: "企邮",
        color: "#2B7BF6",
        domains: &["exmail.qq.com"],
        imap_host: "imap.exmail.qq.com",
        imap_port: 993,
        smtp_host: "smtp.exmail.qq.com",
        smtp_port: 465,
        smtp_starttls: false,
        default_proxy: "",
        auth_kind: AuthKind::AuthCode,
        code_hint: "腾讯企业邮客户端专用密码",
        setup_steps: &[
            "1. 登录腾讯企业邮网页版 exmail.qq.com",
            "2. 进入「设置」→「微信绑定」/「账户安全」开启安全登录",
            "3. 点击「生成客户端专用密码」并填入下方",
        ],
    },
    MailProvider {
        id: "163",
        name: "网易 163 邮箱",
        short_name: "163",
        color: "#D93025",
        domains: &["163.com"],
        imap_host: "imap.163.com",
        imap_port: 993,
        smtp_host: "smtp.163.com",
        smtp_port: 465,
        smtp_starttls: false,
        default_proxy: "",
        auth_kind: AuthKind::AuthCode,
        code_hint: "163 邮箱 IMAP/SMTP 授权密码",
        setup_steps: &[
            "1. 登录 mail.163.com →「设置」→「POP3/SMTP/IMAP」",
            "2. 开启「IMAP/SMTP服务」并新增授权密码",
            "3. 将授权密码填入下方",
        ],
    },
    MailProvider {
        id: "126",
        name: "网易 126 邮箱",
        short_name: "126",
        color: "#1B8C4F",
        domains: &["126.com"],
        imap_host: "imap.126.com",
        imap_port: 993,
        smtp_host: "smtp.126.com",
        smtp_port: 465,
        smtp_starttls: false,
        default_proxy: "",
        auth_kind: AuthKind::AuthCode,
        code_hint: "126 邮箱 IMAP/SMTP 授权密码",
        setup_steps: &[
            "1. 登录 mail.126.com →「设置」→「POP3/SMTP/IMAP」",
            "2. 开启「IMAP/SMTP服务」并新增授权密码",
            "3. 将授权密码填入下方",
        ],
    },
    MailProvider {
        id: "gmail",
        name: "Gmail",
        short_name: "GM",
        color: "#EA4335",
        domains: &["gmail.com", "googlemail.com"],
        imap_host: "imap.gmail.com",
        imap_port: 993,
        smtp_host: "smtp.gmail.com",
        smtp_port: 465,
        smtp_starttls: false,
        default_proxy: "socks5h://127.0.0.1:8800",
        auth_kind: AuthKind::AuthCode,
        code_hint: "Google 16 位应用专用密码（需先开启两步验证）",
        setup_steps: &[
            "1. 登录 myaccount.google.com →「安全性」开启两步验证",
            "2. 进入「应用专用密码」创建名为 baize 的密码",
            "3. 复制 16 位应用专用密码填入下方",
        ],
    },
    MailProvider {
        id: "outlook",
        name: "Outlook / 微软邮",
        short_name: "OL",
        color: "#0078D4",
        domains: &["outlook.com", "hotmail.com", "live.com"],
        imap_host: "outlook.office365.com",
        imap_port: 993,
        smtp_host: "smtp.office365.com",
        smtp_port: 587,
        smtp_starttls: true,
        default_proxy: "socks5h://127.0.0.1:8800",
        auth_kind: AuthKind::AuthCode,
        code_hint: "Microsoft 应用密码（或企业邮 IMAP 授权码）",
        setup_steps: &[
            "1. 登录 account.microsoft.com/security 开启双重验证",
            "2. 生成新的应用密码并填入下方",
        ],
    },
    MailProvider {
        id: "custom",
        name: "自定义 IMAP/SMTP",
        short_name: "邮",
        color: "#6366F1",
        domains: &[],
        imap_host: "",
        imap_port: 993,
        smtp_host: "",
        smtp_port: 465,
        smtp_starttls: false,
        default_proxy: "",
        auth_kind: AuthKind::AuthCode,
        code_hint: "邮箱授权码或专用密码",
        setup_steps: &["填写服务商提供的 IMAP (SSL 993) 与 SMTP (465/587) 地址及授权码"],
    },
];

pub fn find_provider(id: &str) -> Option<&'static MailProvider> {
    let key = id.trim().to_ascii_lowercase();
    PROVIDERS.iter().find(|p| p.id == key)
}

/// Detect the matching provider preset from an email address domain (e.g. `foo@qq.com` → `qq`).
pub fn detect_provider_for_email(email: &str) -> &'static MailProvider {
    let domain = email
        .trim()
        .rsplit_once('@')
        .map(|(_, d)| d.to_ascii_lowercase())
        .unwrap_or_default();
    for p in PROVIDERS {
        if p.domains.iter().any(|d| *d == domain) {
            return p;
        }
    }
    find_provider("custom").unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_detection_maps_qq_and_foxmail_and_falls_back_to_custom() {
        assert_eq!(detect_provider_for_email("12345@qq.com").id, "qq");
        assert_eq!(detect_provider_for_email("alice@foxmail.com").id, "qq");
        assert_eq!(detect_provider_for_email("bob@163.com").id, "163");
        assert_eq!(detect_provider_for_email("user@company.example").id, "custom");
        assert_eq!(SendPolicy::parse("confirm"), Some(SendPolicy::Confirm));
        assert_eq!(SendPolicy::parse("read_only"), Some(SendPolicy::ReadOnly));
        assert_eq!(SendPolicy::parse("bogus"), None);
    }
}
