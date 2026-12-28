//! RFC 2047 header decoding, recursive MIME parser (GBK/GB18030/UTF-8 + attachments),
//! and RFC 5322 UTF-8 outbound message composer.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use base64::Engine;
use encoding_rs::Encoding;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct MailAttachmentMeta {
    pub filename: String,
    pub content_type: String,
    pub size: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedAttachment {
    pub filename: String,
    pub content_type: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ParsedMail {
    pub from: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub date: String,
    pub message_id: String,
    pub text_body: String,
    pub attachments: Vec<ParsedAttachment>,
}

/// Decode a byte slice using the specified MIME charset (UTF-8, GBK, GB18030, GB2312, Big5, etc.).
pub fn decode_charset(bytes: &[u8], charset: &str) -> String {
    let cs = charset.trim().trim_matches('"').to_ascii_lowercase();
    if cs.is_empty() || cs == "utf-8" || cs == "utf8" || cs == "us-ascii" || cs == "ascii" {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let normalized = match cs.as_str() {
        "gb2312" | "gbk" | "gb_2312" | "gb_2312-80" | "x-gbk" => "gb18030",
        other => other,
    };
    if let Some(enc) = Encoding::for_label(normalized.as_bytes()) {
        let (cow, _, _) = enc.decode(bytes);
        cow.into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// Decode quoted-printable bytes (RFC 2045). When `header_mode` is true, `_` becomes space.
pub fn decode_quoted_printable(input: &[u8], header_mode: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let b = input[i];
        if b == b'=' {
            if i + 2 < input.len() && input[i + 1] == b'\r' && input[i + 2] == b'\n' {
                i += 3;
                continue;
            }
            if i + 1 < input.len() && input[i + 1] == b'\n' {
                i += 2;
                continue;
            }
            if i + 2 < input.len()
                && let (Some(h), Some(l)) = (hex_nibble(input[i + 1]), hex_nibble(input[i + 2]))
            {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
            out.push(b);
            i += 1;
        } else if header_mode && b == b'_' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(b);
            i += 1;
        }
    }
    out
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode_base64_relaxed(input: &[u8]) -> Vec<u8> {
    let clean: Vec<u8> = input
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    base64::engine::general_purpose::STANDARD
        .decode(&clean)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(&clean))
        .unwrap_or(clean)
}

/// Decode RFC 2047 encoded words in email headers (`=?charset?B|Q?text?=`),
/// properly collapsing whitespace between adjacent encoded words.
pub fn decode_rfc2047(raw: &str) -> String {
    let s = raw.replace("\r\n", " ").replace('\n', " ");
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    let mut prev_was_encoded = false;

    while let Some(start) = rest.find("=?") {
        let prefix = &rest[..start];
        if !(prev_was_encoded && prefix.chars().all(char::is_whitespace)) {
            out.push_str(prefix);
        }
        let after_start = &rest[start + 2..];
        if let Some(q1) = after_start.find('?') {
            let charset = &after_start[..q1];
            let after_cs = &after_start[q1 + 1..];
            if let Some(q2) = after_cs.find('?') {
                let enc = &after_cs[..q2];
                let after_enc = &after_cs[q2 + 1..];
                if let Some(end) = after_enc.find("?=") {
                    let payload = &after_enc[..end];
                    let bytes = match enc.to_ascii_uppercase().as_str() {
                        "B" => decode_base64_relaxed(payload.as_bytes()),
                        "Q" => decode_quoted_printable(payload.as_bytes(), true),
                        _ => payload.as_bytes().to_vec(),
                    };
                    out.push_str(&decode_charset(&bytes, charset));
                    rest = &after_enc[end + 2..];
                    prev_was_encoded = true;
                    continue;
                }
            }
        }
        out.push_str("=?");
        rest = after_start;
        prev_was_encoded = false;
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// Split raw email/MIME part into unfolded headers `(lowercase_name, raw_value)` and body slice.
pub fn split_headers_body(raw: &[u8]) -> (Vec<(String, String)>, &[u8]) {
    let (hdr_bytes, body) = if let Some(pos) = find_subslice(raw, b"\r\n\r\n") {
        (&raw[..pos], &raw[pos + 4..])
    } else if let Some(pos) = find_subslice(raw, b"\n\n") {
        (&raw[..pos], &raw[pos + 2..])
    } else {
        (raw, &[][..])
    };
    let hdr_str = String::from_utf8_lossy(hdr_bytes);
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in hdr_str.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(last) = headers.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim());
            }
        } else if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    (headers, body)
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn get_header<'a>(headers: &'a [(String, String)], name: &str) -> &'a str {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}

fn extract_param(header_val: &str, key: &str) -> Option<String> {
    let lower_key = key.to_ascii_lowercase();
    for part in header_val.split(';').skip(1) {
        let p = part.trim();
        if let Some((k, v)) = p.split_once('=') {
            let kt = k.trim().to_ascii_lowercase();
            if kt == lower_key || kt == format!("{lower_key}*") {
                let mut val = v.trim().trim_matches('"').to_string();
                // RFC 2231 charset''percent-encoded value
                if kt.ends_with('*')
                    && let Some((_, rest)) = val.split_once("''")
                {
                    val = baize_common::jianmu::percent_decode_query(rest);
                }
                return Some(decode_rfc2047(&val));
            }
        }
    }
    None
}

fn decode_transfer(body: &[u8], encoding: &str) -> Vec<u8> {
    match encoding.trim().to_ascii_lowercase().as_str() {
        "base64" => decode_base64_relaxed(body),
        "quoted-printable" => decode_quoted_printable(body, false),
        _ => body.to_vec(),
    }
}

/// Strip HTML tags and collapse whitespace into readable plain text for mobile display & LLM context.
pub fn html_to_plain_text(html: &str) -> String {
    let mut cleaned = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut skip_block: Option<&'static str> = None;
    let bytes = html.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if let Some(end_tag) = skip_block {
            if bytes[i..].len() >= end_tag.len()
                && html[i..].to_ascii_lowercase().starts_with(end_tag)
            {
                i += end_tag.len();
                skip_block = None;
                continue;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'<' {
            let rest_low = html[i..].to_ascii_lowercase();
            if rest_low.starts_with("<style") {
                skip_block = Some("</style>");
                i += 6;
                continue;
            }
            if rest_low.starts_with("<script") {
                skip_block = Some("</script>");
                i += 7;
                continue;
            }
            if rest_low.starts_with("<br")
                || rest_low.starts_with("</p")
                || rest_low.starts_with("</div")
                || rest_low.starts_with("</li")
                || rest_low.starts_with("</tr")
            {
                cleaned.push('\n');
            }
            in_tag = true;
            i += 1;
            continue;
        }
        if in_tag {
            if bytes[i] == b'>' {
                in_tag = false;
            }
            i += 1;
            continue;
        }
        // Safe UTF-8 char advance
        let ch = html[i..].chars().next().unwrap();
        cleaned.push(ch);
        i += ch.len_utf8();
    }

    let decoded = cleaned
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");

    let mut lines: Vec<String> = Vec::new();
    let mut blank_run = 0usize;
    for raw_line in decoded.lines() {
        let t = raw_line.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !lines.is_empty() {
                lines.push(String::new());
            }
        } else {
            blank_run = 0;
            lines.push(t);
        }
    }
    lines.join("\n").trim().to_string()
}

fn collect_mime_parts(
    raw: &[u8],
    depth: usize,
    plain_parts: &mut Vec<String>,
    html_parts: &mut Vec<String>,
    attachments: &mut Vec<ParsedAttachment>,
) {
    if depth > 8 {
        return;
    }
    let (headers, body) = split_headers_body(raw);
    let ct_raw = get_header(&headers, "content-type");
    let ct_main = ct_raw
        .split(';')
        .next()
        .unwrap_or("text/plain")
        .trim()
        .to_ascii_lowercase();
    let cte = get_header(&headers, "content-transfer-encoding");
    let cd = get_header(&headers, "content-disposition");
    let charset = extract_param(ct_raw, "charset").unwrap_or_else(|| "utf-8".into());

    if ct_main.starts_with("multipart/")
        && let Some(boundary) = extract_param(ct_raw, "boundary")
    {
        let marker = format!("--{boundary}");
        let marker_bytes = marker.as_bytes();
        let mut cursor = 0usize;
        while let Some(rel) = find_subslice(&body[cursor..], marker_bytes) {
            let part_start = cursor + rel + marker_bytes.len();
            if body.get(part_start..part_start + 2) == Some(b"--") {
                break;
            }
            let content_start = if body.get(part_start..part_start + 2) == Some(b"\r\n") {
                part_start + 2
            } else if body.get(part_start) == Some(&b'\n') {
                part_start + 1
            } else {
                part_start
            };
            let next_pos = find_subslice(&body[content_start..], marker_bytes)
                .map(|n| content_start + n)
                .unwrap_or(body.len());
            let mut slice = &body[content_start..next_pos];
            if slice.ends_with(b"\r\n") {
                slice = &slice[..slice.len() - 2];
            } else if slice.ends_with(b"\n") {
                slice = &slice[..slice.len() - 1];
            }
            if !slice.is_empty() {
                collect_mime_parts(slice, depth + 1, plain_parts, html_parts, attachments);
            }
            cursor = next_pos;
            if cursor >= body.len() {
                break;
            }
        }
        return;
    }

    let filename = extract_param(cd, "filename").or_else(|| extract_param(ct_raw, "name"));
    let is_attachment = cd.to_ascii_lowercase().starts_with("attachment")
        || (filename.is_some() && !ct_main.starts_with("text/"));

    let decoded = decode_transfer(body, cte);
    if is_attachment {
        let fname = filename.unwrap_or_else(|| "attachment.bin".into());
        attachments.push(ParsedAttachment {
            filename: sanitize_filename(&fname),
            content_type: ct_main,
            data: decoded,
        });
    } else if ct_main == "text/plain" || ct_main.is_empty() {
        plain_parts.push(decode_charset(&decoded, &charset));
    } else if ct_main == "text/html" {
        html_parts.push(decode_charset(&decoded, &charset));
    }
}

/// Parse a raw RFC 5322 / MIME email into decoded headers, readable body, and attachments.
pub fn parse_raw_mail(raw: &[u8]) -> ParsedMail {
    let (headers, _) = split_headers_body(raw);
    let from = decode_rfc2047(get_header(&headers, "from"));
    let to = decode_rfc2047(get_header(&headers, "to"));
    let cc = decode_rfc2047(get_header(&headers, "cc"));
    let subject = decode_rfc2047(get_header(&headers, "subject"));
    let date = get_header(&headers, "date").to_string();
    let message_id = get_header(&headers, "message-id").to_string();

    let mut plain_parts = Vec::new();
    let mut html_parts = Vec::new();
    let mut attachments = Vec::new();
    collect_mime_parts(raw, 0, &mut plain_parts, &mut html_parts, &mut attachments);

    let text_body = if !plain_parts.is_empty() {
        plain_parts.join("\n\n").trim().to_string()
    } else if !html_parts.is_empty() {
        html_to_plain_text(&html_parts.join("\n"))
    } else {
        String::new()
    };

    ParsedMail {
        from,
        to,
        cc,
        subject,
        date,
        message_id,
        text_body,
        attachments,
    }
}

pub fn sanitize_filename(name: &str) -> String {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("attachment.bin")
        .trim();
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && *c != '\\' && *c != '\0')
        .collect();
    let clean = clean.trim_matches('.').trim();
    if clean.is_empty() {
        "attachment.bin".to_string()
    } else {
        clean.chars().take(120).collect()
    }
}

/// Save an email attachment safely under `/home/files/` (deduplicating collisions with `_2`, `_3`...).
pub fn save_attachment_to_files(home: &Path, filename: &str, data: &[u8]) -> Result<PathBuf> {
    let dir = baize_common::jianmu::files_dir(home);
    fs::create_dir_all(&dir)?;
    let safe = sanitize_filename(filename);
    let mut cand = dir.join(&safe);
    if cand.exists() {
        let stem = Path::new(&safe)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("attachment");
        let ext = Path::new(&safe).extension().and_then(|s| s.to_str());
        for idx in 2..=999 {
            let next_name = match ext {
                Some(e) if !e.is_empty() => format!("{stem}_{idx}.{e}"),
                _ => format!("{stem}_{idx}"),
            };
            let next = dir.join(next_name);
            if !next.exists() {
                cand = next;
                break;
            }
        }
    }
    fs::write(&cand, data)?;
    Ok(cand)
}

/// Outbound MIME file attachment ready for RFC 5322 `multipart/mixed` encoding.
#[derive(Debug, Clone)]
pub struct OutboundAttachment {
    pub filename: String,
    pub content_type: String,
    pub data: Vec<u8>,
}

const MAX_TOTAL_ATTACHMENT_BYTES: usize = 20 * 1024 * 1024;

pub fn guess_mime_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("pdf") => "application/pdf",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("csv") => "text/csv; charset=utf-8",
        Some("txt") | Some("md") | Some("log") => "text/plain; charset=utf-8",
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Validate and load outbound attachment files (blocks `.secret` files and enforces 20 MB total cap).
pub fn load_outbound_attachments(paths: &[String]) -> Result<Vec<OutboundAttachment>> {
    let mut out = Vec::with_capacity(paths.len());
    let mut total = 0usize;
    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let p = Path::new(trimmed);
        let fname = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("attachment.bin");
        if fname == ".secret" || fname.ends_with(".secret") || trimmed.contains("/.secret") {
            anyhow::bail!("安全限制：禁止将凭证文件作为邮件附件：{trimmed}");
        }
        if !p.is_file() {
            anyhow::bail!("附件文件不存在：{trimmed}");
        }
        let data = fs::read(p)
            .map_err(|e| anyhow::anyhow!("读取附件失败 ({trimmed}): {e}"))?;
        total = total.saturating_add(data.len());
        if total > MAX_TOTAL_ATTACHMENT_BYTES {
            anyhow::bail!("附件总大小超过 20 MB 上限");
        }
        out.push(OutboundAttachment {
            filename: sanitize_filename(fname),
            content_type: guess_mime_type(p).to_string(),
            data,
        });
    }
    Ok(out)
}

/// Encode a UTF-8 header value with RFC 2047 base64 if it contains any non-ASCII byte.
pub fn encode_rfc2047_utf8(s: &str) -> String {
    let clean = s.replace(['\r', '\n'], " ");
    if clean.is_ascii() {
        return clean;
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(clean.as_bytes());
    format!("=?UTF-8?B?{b64}?=")
}

fn push_b64_wrapped(out: &mut String, bytes: &[u8]) {
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    for chunk in b64.as_bytes().chunks(76) {
        out.push_str(std::str::from_utf8(chunk).unwrap_or(""));
        out.push_str("\r\n");
    }
}

/// Compose an RFC 5322 UTF-8 email payload ready for SMTP `DATA` (plain text).
pub fn build_rfc5322_message(
    from_email: &str,
    to: &str,
    cc: &str,
    subject: &str,
    body: &str,
) -> String {
    build_rfc5322_message_full(from_email, to, cc, subject, body, "", &[])
}

/// Compose an RFC 5322 UTF-8 email with optional `In-Reply-To`/`References` and MIME attachments.
#[allow(clippy::too_many_arguments)]
pub fn build_rfc5322_message_full(
    from_email: &str,
    to: &str,
    cc: &str,
    subject: &str,
    body: &str,
    in_reply_to: &str,
    attachments: &[OutboundAttachment],
) -> String {
    let date = chrono::Utc::now().to_rfc2822();
    let domain = from_email
        .rsplit_once('@')
        .map(|(_, d)| d)
        .unwrap_or("baize.local");
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let msg_id = format!("<baize-{now_ms}@{domain}>");

    let mut msg = String::new();
    msg.push_str(&format!("From: <{}>\r\n", from_email.trim()));
    msg.push_str(&format!("To: {}\r\n", to.trim().replace(['\r', '\n'], "")));
    if !cc.trim().is_empty() {
        msg.push_str(&format!("Cc: {}\r\n", cc.trim().replace(['\r', '\n'], "")));
    }
    msg.push_str(&format!("Subject: {}\r\n", encode_rfc2047_utf8(subject)));
    msg.push_str(&format!("Date: {date}\r\n"));
    msg.push_str(&format!("Message-ID: {msg_id}\r\n"));
    let reply_id = in_reply_to.trim().replace(['\r', '\n'], "");
    if !reply_id.is_empty() {
        msg.push_str(&format!("In-Reply-To: {reply_id}\r\n"));
        msg.push_str(&format!("References: {reply_id}\r\n"));
    }
    msg.push_str("MIME-Version: 1.0\r\n");

    if attachments.is_empty() {
        msg.push_str("Content-Type: text/plain; charset=utf-8\r\n");
        msg.push_str("Content-Transfer-Encoding: base64\r\n");
        msg.push_str("\r\n");
        push_b64_wrapped(&mut msg, body.as_bytes());
    } else {
        let boundary = format!("baize-mixed-{now_ms}");
        msg.push_str(&format!(
            "Content-Type: multipart/mixed; boundary=\"{boundary}\"\r\n"
        ));
        msg.push_str("\r\n");
        msg.push_str(&format!("--{boundary}\r\n"));
        msg.push_str("Content-Type: text/plain; charset=utf-8\r\n");
        msg.push_str("Content-Transfer-Encoding: base64\r\n");
        msg.push_str("\r\n");
        push_b64_wrapped(&mut msg, body.as_bytes());

        for att in attachments {
            let enc_name = encode_rfc2047_utf8(&att.filename);
            msg.push_str(&format!("--{boundary}\r\n"));
            msg.push_str(&format!(
                "Content-Type: {}; name=\"{enc_name}\"\r\n",
                att.content_type
            ));
            msg.push_str(&format!(
                "Content-Disposition: attachment; filename=\"{enc_name}\"\r\n"
            ));
            msg.push_str("Content-Transfer-Encoding: base64\r\n");
            msg.push_str("\r\n");
            push_b64_wrapped(&mut msg, &att.data);
        }
        msg.push_str(&format!("--{boundary}--\r\n"));
    }
    msg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_qq_gbk_and_utf8_headers_and_multipart_attachments() {
        // UTF-8 Base64 RFC 2047 subject
        let subj = encode_rfc2047_utf8("QQ邮箱测试邮件");
        assert_eq!(decode_rfc2047(&subj), "QQ邮箱测试邮件");

        // GBK Base64 RFC 2047 header (classic QQ Mail format)
        let (gbk_bytes, _, _) = encoding_rs::GB18030.encode("账单通知");
        let gbk_b64 = base64::engine::general_purpose::STANDARD.encode(gbk_bytes.as_ref());
        assert_eq!(decode_rfc2047(&format!("=?GBK?B?{gbk_b64}?=")), "账单通知");

        // Multipart email with plain text + attachment
        let attach_b64 = base64::engine::general_purpose::STANDARD.encode(b"PDF-DATA");
        let raw = format!(
            "From: =?UTF-8?B?{}?= <alice@qq.com>\r\n\
             To: bob@qq.com\r\n\
             Subject: {subj}\r\n\
             Content-Type: multipart/mixed; boundary=\"bnd123\"\r\n\r\n\
             --bnd123\r\n\
             Content-Type: text/plain; charset=utf-8\r\n\r\n\
             你好，请查收附件。\r\n\
             --bnd123\r\n\
             Content-Type: application/pdf; name=\"report.pdf\"\r\n\
             Content-Disposition: attachment; filename=\"../../report.pdf\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n\
             {attach_b64}\r\n\
             --bnd123--\r\n",
            base64::engine::general_purpose::STANDARD.encode("张三".as_bytes())
        );
        let parsed = parse_raw_mail(raw.as_bytes());
        assert!(parsed.from.contains("张三"));
        assert_eq!(parsed.subject, "QQ邮箱测试邮件");
        assert_eq!(parsed.text_body, "你好，请查收附件。");
        assert_eq!(parsed.attachments.len(), 1);
        assert_eq!(parsed.attachments[0].filename, "report.pdf");
        assert_eq!(parsed.attachments[0].data, b"PDF-DATA");
    }

    #[test]
    fn builds_multipart_reply_with_attachments_and_blocks_secret_files() {
        let dir = std::env::temp_dir().join(format!("baize-mime-att-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let jpg = dir.join("退款截图.jpg");
        let sec = dir.join(".secret");
        fs::write(&jpg, b"\xFF\xD8\xFF\xE0FAKEJPG").unwrap();
        fs::write(&sec, b"topsecret").unwrap();

        // Negative: `.secret` and missing files must be rejected
        assert!(load_outbound_attachments(&[sec.to_string_lossy().into()]).is_err());
        assert!(load_outbound_attachments(&[dir.join("missing.jpg").to_string_lossy().into()]).is_err());

        // Positive: load jpg, compose multipart/mixed reply with In-Reply-To, roundtrip parse
        let atts = load_outbound_attachments(&[jpg.to_string_lossy().into()]).unwrap();
        assert_eq!(atts.len(), 1);
        assert_eq!(atts[0].content_type, "image/jpeg");
        let raw = build_rfc5322_message_full(
            "4505225@qq.com",
            "cs@helipay.com",
            "zhongxiang@helipay.com",
            "Re: 腾讯投诉-测试",
            "已完成全额退款，请查收附件。",
            "<orig-123@helipay>",
            &atts,
        );
        assert!(raw.contains("In-Reply-To: <orig-123@helipay>\r\n"));
        assert!(raw.contains("References: <orig-123@helipay>\r\n"));
        let parsed = parse_raw_mail(raw.as_bytes());
        assert_eq!(parsed.subject, "Re: 腾讯投诉-测试");
        assert_eq!(parsed.text_body, "已完成全额退款，请查收附件。");
        assert_eq!(parsed.attachments.len(), 1);
        assert_eq!(parsed.attachments[0].filename, "退款截图.jpg");
        assert_eq!(parsed.attachments[0].data, b"\xFF\xD8\xFF\xE0FAKEJPG");

        let _ = fs::remove_dir_all(&dir);
    }
}
