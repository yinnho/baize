//! Minimal pure-Rust SMTP TLS / STARTTLS client (`AUTH LOGIN`, RFC 5321).

use std::io::{BufRead, BufReader, Read, Write};

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;

use crate::mime::{build_rfc5322_message_full, OutboundAttachment};
use crate::tls::{connect_tcp_with_proxy, connect_tls_with_proxy, upgrade_tls};

struct SmtpSession<S: Read + Write> {
    reader: BufReader<S>,
}

impl<S: Read + Write> SmtpSession<S> {
    fn new(stream: S) -> Result<Self> {
        let mut s = Self {
            reader: BufReader::new(stream),
        };
        let (code, msg) = s.read_reply()?;
        if code != 220 {
            bail!("SMTP 握手失败 ({code}): {msg}");
        }
        Ok(s)
    }

    fn read_reply(&mut self) -> Result<(u16, String)> {
        let mut lines = Vec::new();
        let mut code = 0u16;
        loop {
            let mut line = String::new();
            let n = self.reader.read_line(&mut line)?;
            if n == 0 {
                bail!("SMTP 连接已关闭");
            }
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if trimmed.len() >= 3
                && let Ok(c) = trimmed[..3].parse::<u16>()
            {
                code = c;
            }
            lines.push(trimmed.to_string());
            if trimmed.len() < 4 || trimmed.as_bytes()[3] != b'-' {
                break;
            }
        }
        Ok((code, lines.join(" | ")))
    }

    fn cmd(&mut self, line: &str, expected: &[u16]) -> Result<String> {
        self.reader
            .get_mut()
            .write_all(format!("{line}\r\n").as_bytes())?;
        self.reader.get_mut().flush()?;
        let (code, msg) = self.read_reply()?;
        if !expected.contains(&code) {
            bail!("SMTP 错误 ({code}): {msg}");
        }
        Ok(msg)
    }

    fn ehlo(&mut self) -> Result<()> {
        self.cmd("EHLO baize.local", &[250])?;
        Ok(())
    }

    fn auth_login(&mut self, email: &str, auth_code: &str) -> Result<()> {
        let b64 = base64::engine::general_purpose::STANDARD;
        self.cmd("AUTH LOGIN", &[334]).map_err(|e| {
            anyhow!("SMTP AUTH LOGIN 被拒：{e}")
        })?;
        self.cmd(&b64.encode(email.as_bytes()), &[334])?;
        self.cmd(&b64.encode(auth_code.as_bytes()), &[235]).map_err(|e| {
            anyhow!(
                "SMTP 授权码校验失败（请确认填写的是 16 位授权码而非 QQ 登录密码）：{e}"
            )
        })?;
        Ok(())
    }

    fn send_message(
        &mut self,
        from_email: &str,
        to_list: &[String],
        cc_list: &[String],
        raw_rfc5322: &str,
    ) -> Result<()> {
        self.cmd(&format!("MAIL FROM:<{}>", from_email.trim()), &[250])?;
        let mut seen = std::collections::HashSet::new();
        for rcpt in to_list.iter().chain(cc_list.iter()) {
            let clean = rcpt.trim();
            if seen.insert(clean.to_ascii_lowercase()) {
                self.cmd(&format!("RCPT TO:<{clean}>"), &[250, 251])?;
            }
        }
        self.cmd("DATA", &[354])?;
        // RFC 5321 dot-stuffing
        let mut payload = String::with_capacity(raw_rfc5322.len() + 16);
        for line in raw_rfc5322.split("\r\n") {
            if line.starts_with('.') {
                payload.push('.');
            }
            payload.push_str(line);
            payload.push_str("\r\n");
        }
        payload.push_str(".\r\n");
        self.reader.get_mut().write_all(payload.as_bytes())?;
        self.reader.get_mut().flush()?;
        let (code, msg) = self.read_reply()?;
        if code != 250 {
            bail!("SMTP 发信被拒 ({code}): {msg}");
        }
        Ok(())
    }

    fn quit(&mut self) {
        let _ = self.cmd("QUIT", &[221, 250]);
    }
}

fn parse_recipients(raw: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for part in raw.split([',', ';']) {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        let addr = if let (Some(l), Some(r)) = (t.find('<'), t.find('>'))
            && r > l + 1
        {
            t[l + 1..r].trim()
        } else {
            t
        };
        if !addr.contains('@') || addr.contains('\r') || addr.contains('\n') {
            bail!("收件人邮箱格式无效：{t}");
        }
        out.push(addr.to_string());
    }
    Ok(out)
}

fn with_smtp<F, R>(
    host: &str,
    port: u16,
    starttls: bool,
    proxy: &str,
    email: &str,
    auth_code: &str,
    f: F,
) -> Result<R>
where
    F: FnOnce(&mut SmtpSession<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>>) -> Result<R>,
{
    let tls_stream = if starttls {
        let tcp = connect_tcp_with_proxy(host, port, proxy)
            .with_context(|| format!("连接 SMTP {host}:{port} 失败"))?;
        let mut plain = SmtpSession::new(tcp)?;
        plain.ehlo()?;
        plain.cmd("STARTTLS", &[220])?;
        let raw_tcp = plain.reader.into_inner();
        upgrade_tls(raw_tcp, host)?
    } else {
        connect_tls_with_proxy(host, port, proxy)
            .with_context(|| format!("连接 SMTP {host}:{port} 失败"))?
    };

    let mut session = if starttls {
        SmtpSession {
            reader: BufReader::new(tls_stream),
        }
    } else {
        SmtpSession::new(tls_stream)?
    };
    session.ehlo()?;
    session.auth_login(email, auth_code)?;
    let res = f(&mut session);
    session.quit();
    res
}

pub fn verify_smtp(
    host: &str,
    port: u16,
    starttls: bool,
    proxy: &str,
    email: &str,
    auth_code: &str,
) -> Result<()> {
    with_smtp(host, port, starttls, proxy, email, auth_code, |_| Ok(()))
}

#[allow(clippy::too_many_arguments)]
pub fn send_smtp(
    host: &str,
    port: u16,
    starttls: bool,
    proxy: &str,
    from_email: &str,
    auth_code: &str,
    to: &str,
    cc: &str,
    subject: &str,
    body: &str,
) -> Result<()> {
    send_smtp_with_options(
        host,
        port,
        starttls,
        proxy,
        from_email,
        auth_code,
        to,
        cc,
        subject,
        body,
        "",
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
pub fn send_smtp_with_options(
    host: &str,
    port: u16,
    starttls: bool,
    proxy: &str,
    from_email: &str,
    auth_code: &str,
    to: &str,
    cc: &str,
    subject: &str,
    body: &str,
    in_reply_to: &str,
    attachments: &[OutboundAttachment],
) -> Result<()> {
    let to_list = parse_recipients(to)?;
    if to_list.is_empty() {
        bail!("收件人不能为空");
    }
    let cc_list = parse_recipients(cc)?;
    let raw = build_rfc5322_message_full(
        from_email,
        to,
        cc,
        subject,
        body,
        in_reply_to,
        attachments,
    );
    with_smtp(host, port, starttls, proxy, from_email, auth_code, |s| {
        s.send_message(from_email, &to_list, &cc_list, &raw)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct MockSmtp {
        read: Cursor<Vec<u8>>,
        written: Vec<u8>,
    }
    impl Read for MockSmtp {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.read.read(buf)
        }
    }
    impl Write for MockSmtp {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn smtp_auth_login_and_send_with_dot_stuffing() {
        let wire = b"220 smtp.qq.com Esmtp\r\n\
                     250-smtp.qq.com\r\n\
                     250 AUTH LOGIN PLAIN\r\n\
                     334 VXNlcm5hbWU6\r\n\
                     334 UGFzc3dvcmQ6\r\n\
                     235 Authentication successful\r\n\
                     250 OK\r\n\
                     250 OK\r\n\
                     354 End data with <CR><LF>.<CR><LF>\r\n\
                     250 OK queued\r\n\
                     221 Bye\r\n";
        let mock = MockSmtp {
            read: Cursor::new(wire.to_vec()),
            written: Vec::new(),
        };
        let mut s = SmtpSession::new(mock).unwrap();
        s.ehlo().unwrap();
        s.auth_login("123@qq.com", "code123456789012").unwrap();
        s.send_message(
            "123@qq.com",
            &["bob@qq.com".into()],
            &[],
            "Subject: Test\r\n\r\n.leading-dot",
        )
        .unwrap();
        s.quit();
        let sent = String::from_utf8_lossy(&s.reader.into_inner().written).into_owned();
        assert!(sent.contains("AUTH LOGIN\r\n"));
        assert!(sent.contains("..leading-dot\r\n.\r\n"));
        assert!(parse_recipients("Alice <a@qq.com>, b@163.com").unwrap().len() == 2);
        assert!(parse_recipients("invalid-addr").is_err());
    }
}
