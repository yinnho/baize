//! Minimal, rock-solid RFC 3501 IMAP4rev1 TLS client (QQ Mail / 163 / Gmail / Outlook).

use std::io::{BufRead, BufReader, Read, Write};

use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;

use crate::mime::{decode_rfc2047, parse_raw_mail, split_headers_body, ParsedMail};
use crate::tls::connect_tls_with_proxy;

#[derive(Debug, Clone, Serialize)]
pub struct MailHeader {
    pub uid: u32,
    pub unseen: bool,
    pub from: String,
    pub to: String,
    pub subject: String,
    pub date: String,
    pub message_id: String,
}

#[derive(Debug)]
struct ImapResponseItem {
    line: String,
    literals: Vec<Vec<u8>>,
}

struct ImapClient<S: Read + Write> {
    reader: BufReader<S>,
    tag_seq: u32,
}

impl<S: Read + Write> ImapClient<S> {
    fn new(stream: S) -> Result<Self> {
        let mut client = Self {
            reader: BufReader::new(stream),
            tag_seq: 0,
        };
        let greeting = client.read_line_raw()?;
        if !greeting.starts_with("* OK") && !greeting.starts_with("* PREAUTH") {
            bail!("IMAP 服务器握手异常：{}", greeting.trim());
        }
        Ok(client)
    }

    fn read_line_raw(&mut self) -> Result<String> {
        let mut buf = Vec::new();
        let n = self.reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            bail!("IMAP 连接已关闭");
        }
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    fn parse_literal_len(line: &str) -> Option<usize> {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if !trimmed.ends_with('}') {
            return None;
        }
        let open = trimmed.rfind('{')?;
        let inner = &trimmed[open + 1..trimmed.len() - 1];
        let digits = inner.strip_suffix('+').unwrap_or(inner);
        digits.parse::<usize>().ok()
    }

    fn cmd(&mut self, command: &str) -> Result<Vec<ImapResponseItem>> {
        self.tag_seq += 1;
        let tag = format!("A{:04}", self.tag_seq);
        let wire = format!("{tag} {command}\r\n");
        self.reader.get_mut().write_all(wire.as_bytes())?;
        self.reader.get_mut().flush()?;

        let mut items = Vec::new();
        let tag_prefix = format!("{tag} ");
        loop {
            let first = self.read_line_raw()?;
            if let Some(rest) = first.strip_prefix(&tag_prefix) {
                let status = rest.trim();
                if status.to_ascii_uppercase().starts_with("OK") {
                    return Ok(items);
                }
                bail!("IMAP 命令失败: {status}");
            }
            let mut full_line = first.trim_end_matches(['\r', '\n']).to_string();
            let mut literals = Vec::new();
            let mut cur_line = first;
            while let Some(lit_len) = Self::parse_literal_len(&cur_line) {
                if lit_len > 25 * 1024 * 1024 {
                    bail!("IMAP 邮件体积超过 25 MB 保护上限");
                }
                let mut lit = vec![0u8; lit_len];
                self.reader.read_exact(&mut lit)?;
                literals.push(lit);
                let cont = self.read_line_raw()?;
                full_line.push(' ');
                full_line.push_str(cont.trim_end_matches(['\r', '\n']));
                cur_line = cont;
            }
            items.push(ImapResponseItem {
                line: full_line,
                literals,
            });
        }
    }

    fn login(&mut self, email: &str, auth_code: &str) -> Result<()> {
        let cmd = format!("LOGIN {} {}", imap_quote(email), imap_quote(auth_code));
        self.cmd(&cmd).map_err(|e| {
            anyhow!(
                "IMAP 授权认证失败（请确认填写的是 16 位授权码而非登录密码，且已开启 IMAP/SMTP 服务）：{e}"
            )
        })?;
        // Send RFC 2971 ID (required by 163/126 Mail, harmless on QQ/Gmail/Outlook)
        let _ = self.cmd("ID (\"name\" \"baize-mail\" \"version\" \"1.0\" \"vendor\" \"baize\")");
        Ok(())
    }

    fn select_folder(&mut self, folder: &str) -> Result<()> {
        let safe = folder.trim();
        let name = if safe.is_empty() { "INBOX" } else { safe };
        self.cmd(&format!("SELECT {}", imap_quote(name)))?;
        Ok(())
    }

    fn uid_search_all(&mut self) -> Result<Vec<u32>> {
        let items = self.cmd("UID SEARCH ALL")?;
        let mut uids = Vec::new();
        for item in items {
            if let Some(rest) = item.line.strip_prefix("* SEARCH") {
                for tok in rest.split_whitespace() {
                    if let Ok(u) = tok.parse::<u32>() {
                        uids.push(u);
                    }
                }
            }
        }
        Ok(uids)
    }

    fn fetch_headers(&mut self, uids: &[u32]) -> Result<Vec<MailHeader>> {
        if uids.is_empty() {
            return Ok(Vec::new());
        }
        let seq: String = uids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let cmd = format!(
            "UID FETCH {seq} (UID FLAGS BODY.PEEK[HEADER.FIELDS (FROM TO SUBJECT DATE MESSAGE-ID)])"
        );
        let items = self.cmd(&cmd)?;
        let mut out = Vec::new();
        for item in items {
            if !item.line.starts_with("* ") || !item.line.contains("FETCH") {
                continue;
            }
            let Some(uid) = extract_uid(&item.line) else {
                continue;
            };
            let unseen = !item.line.to_ascii_lowercase().contains("\\seen");
            let hdr_bytes = item.literals.first().map(Vec::as_slice).unwrap_or(&[]);
            let (hdrs, _) = split_headers_body(hdr_bytes);
            let get = |k: &str| {
                hdrs.iter()
                    .find(|(n, _)| n == k)
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("")
            };
            out.push(MailHeader {
                uid,
                unseen,
                from: decode_rfc2047(get("from")),
                to: decode_rfc2047(get("to")),
                subject: decode_rfc2047(get("subject")),
                date: get("date").to_string(),
                message_id: get("message-id").to_string(),
            });
        }
        // Newest UID first
        out.sort_by_key(|a| std::cmp::Reverse(a.uid));
        Ok(out)
    }

    fn fetch_raw_message(&mut self, uid: u32) -> Result<Vec<u8>> {
        let cmd = format!("UID FETCH {uid} (UID BODY.PEEK[])");
        let items = self.cmd(&cmd)?;
        for item in items {
            if let Some(raw) = item.literals.into_iter().max_by_key(Vec::len)
                && !raw.is_empty()
            {
                return Ok(raw);
            }
        }
        bail!("未找到 UID={uid} 的邮件内容")
    }

    fn logout(&mut self) {
        let _ = self.cmd("LOGOUT");
    }
}

fn imap_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        if ch == '\\' || ch == '"' {
            out.push('\\');
        }
        if !ch.is_control() {
            out.push(ch);
        }
    }
    out.push('"');
    out
}

fn extract_uid(fetch_line: &str) -> Option<u32> {
    let upper = fetch_line.to_ascii_uppercase();
    let idx = upper.find("UID ")?;
    let rest = &fetch_line[idx + 4..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok()
}

pub fn verify_imap(
    host: &str,
    port: u16,
    proxy: &str,
    email: &str,
    auth_code: &str,
) -> Result<usize> {
    let stream = connect_tls_with_proxy(host, port, proxy)
        .with_context(|| format!("连接 IMAP {host}:{port} 失败"))?;
    let mut client = ImapClient::new(stream)?;
    client.login(email, auth_code)?;
    client.select_folder("INBOX")?;
    let uids = client.uid_search_all()?;
    client.logout();
    Ok(uids.len())
}

pub fn fetch_inbox_headers(
    host: &str,
    port: u16,
    proxy: &str,
    email: &str,
    auth_code: &str,
    folder: &str,
    limit: usize,
) -> Result<(usize, Vec<MailHeader>)> {
    let stream = connect_tls_with_proxy(host, port, proxy)
        .with_context(|| format!("连接 IMAP {host}:{port} 失败"))?;
    let mut client = ImapClient::new(stream)?;
    client.login(email, auth_code)?;
    client.select_folder(folder)?;
    let all_uids = client.uid_search_all()?;
    let total = all_uids.len();
    let cap = limit.clamp(1, 100);
    let slice = if all_uids.len() > cap {
        &all_uids[all_uids.len() - cap..]
    } else {
        &all_uids[..]
    };
    let headers = client.fetch_headers(slice)?;
    client.logout();
    Ok((total, headers))
}

/// UTF-8 safe inbox search over the most recent `scan_limit` messages (works identically on
/// QQ Mail, 163, Gmail, and servers without RFC 6855 UTF-8 SEARCH support).
#[allow(clippy::too_many_arguments)]
pub fn search_inbox_headers(
    host: &str,
    port: u16,
    proxy: &str,
    email: &str,
    auth_code: &str,
    folder: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<MailHeader>> {
    let q = query.trim().to_ascii_lowercase();
    let (_, recent) = fetch_inbox_headers(host, port, proxy, email, auth_code, folder, 80)?;
    if q.is_empty() {
        return Ok(recent.into_iter().take(limit.clamp(1, 50)).collect());
    }
    let matched: Vec<MailHeader> = recent
        .into_iter()
        .filter(|h| {
            h.subject.to_ascii_lowercase().contains(&q)
                || h.from.to_ascii_lowercase().contains(&q)
                || h.to.to_ascii_lowercase().contains(&q)
        })
        .take(limit.clamp(1, 50))
        .collect();
    Ok(matched)
}

pub fn read_imap_message(
    host: &str,
    port: u16,
    proxy: &str,
    email: &str,
    auth_code: &str,
    folder: &str,
    uid: u32,
) -> Result<ParsedMail> {
    let stream = connect_tls_with_proxy(host, port, proxy)
        .with_context(|| format!("连接 IMAP {host}:{port} 失败"))?;
    let mut client = ImapClient::new(stream)?;
    client.login(email, auth_code)?;
    client.select_folder(folder)?;
    let raw = client.fetch_raw_message(uid)?;
    client.logout();
    Ok(parse_raw_mail(&raw))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct MockStream {
        read: Cursor<Vec<u8>>,
        written: Vec<u8>,
    }

    impl Read for MockStream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.read.read(buf)
        }
    }
    impl Write for MockStream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn imap_client_parses_literals_flags_and_rejects_bad_auth() {
        let hdr = b"From: alice@qq.com\r\nSubject: =?UTF-8?B?5rWL6K+V?=\r\nDate: Mon, 28 Dec 2026 11:00:00 +0800\r\n\r\n";
        let wire = format!(
            "* OK [CAPABILITY IMAP4rev1] QQMail Ready\r\n\
             A0001 OK LOGIN completed\r\n\
             A0002 OK ID completed\r\n\
             * 1 EXISTS\r\n\
             A0003 OK [READ-WRITE] SELECT completed\r\n\
             * SEARCH 42\r\n\
             A0004 OK SEARCH completed\r\n\
             * 1 FETCH (UID 42 FLAGS () BODY[HEADER.FIELDS (FROM TO SUBJECT DATE MESSAGE-ID)] {{{}}}\r\n\
             {}\
             )\r\n\
             A0005 OK FETCH completed\r\n",
            hdr.len(),
            String::from_utf8_lossy(hdr)
        );
        let mock = MockStream {
            read: Cursor::new(wire.into_bytes()),
            written: Vec::new(),
        };
        let mut c = ImapClient::new(mock).unwrap();
        c.login("123@qq.com", "code123456789012").unwrap();
        c.select_folder("INBOX").unwrap();
        let uids = c.uid_search_all().unwrap();
        assert_eq!(uids, vec![42]);
        let hs = c.fetch_headers(&uids).unwrap();
        assert_eq!(hs.len(), 1);
        assert_eq!(hs[0].uid, 42);
        assert!(hs[0].unseen);
        assert_eq!(hs[0].subject, "测试");

        // Negative: bad auth returns actionable Chinese error
        let bad = MockStream {
            read: Cursor::new(
                b"* OK QQMail\r\nA0001 NO Login fail, use authorization code\r\n".to_vec(),
            ),
            written: Vec::new(),
        };
        let mut c2 = ImapClient::new(bad).unwrap();
        let err = c2.login("123@qq.com", "wrong").unwrap_err().to_string();
        assert!(err.contains("16 位授权码"), "err={err}");
    }
}
