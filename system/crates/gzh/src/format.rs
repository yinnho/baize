//! WeChat Official Account Markdown → inline-styled HTML formatter.
//!
//! Inherits all battle-tested WeChat MP survival rules from `wechat-oa-post` & `gzh-post`:
//! - Inline styles ONLY (`<style>` blocks are stripped by WeChat)
//! - External links rendered as colored `<span>` (ZERO `<a href>` which subscription accounts strip)
//! - `[[IMG0]]` / `[[KEY]]` image placeholders preserved for post-upload `mmbiz` URL injection
//! - Clean accent-bar `h2`, tinted quote cards, dark code blocks, readable 15px / 1.85 line-height

use std::collections::HashMap;

use anyhow::{bail, Result};

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn sanitize_color(color: &str) -> &str {
    let c = color.trim();
    if c.starts_with('#')
        && (c.len() == 4 || c.len() == 7)
        && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        c
    } else {
        "#07c160"
    }
}

/// Render inline markdown (`**bold**`, `` `code` ``, `[text](url)`, bare `https://...`)
/// into safe inline-styled WeChat HTML with ZERO `<a href>`.
fn render_inline(raw: &str, accent: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 32);
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        // Bold: **...**
        if raw[i..].starts_with("**")
            && let Some(end) = raw[i + 2..].find("**")
        {
            let inner = &raw[i + 2..i + 2 + end];
            out.push_str("<strong style=\"color:#111827;font-weight:700;\">");
            out.push_str(&esc_html(inner));
            out.push_str("</strong>");
            i += 4 + end;
            continue;
        }
        // Inline code: `...`
        if bytes[i] == b'`'
            && let Some(end) = raw[i + 1..].find('`')
        {
            let inner = &raw[i + 1..i + 1 + end];
            out.push_str(
                "<code style=\"background:#f3f4f6;color:#111827;padding:2px 6px;border-radius:4px;font-size:13px;font-family:Menlo,Consolas,monospace;\">",
            );
            out.push_str(&esc_html(inner));
            out.push_str("</code>");
            i += 2 + end;
            continue;
        }
        // Markdown link: [label](url) -> colored <span> (no <a> stripped by WeChat!)
        if bytes[i] == b'['
            && let Some(rb) = raw[i + 1..].find("](")
            && let Some(rp) = raw[i + 1 + rb + 2..].find(')')
        {
            let label = &raw[i + 1..i + 1 + rb];
            let url = &raw[i + 1 + rb + 2..i + 1 + rb + 2 + rp];
            out.push_str(&format!(
                "<span style=\"color:{accent};font-weight:500;\">{}</span>",
                esc_html(label)
            ));
            if !url.is_empty() && url != label {
                out.push_str(&format!(
                    " <span style=\"color:#6b7280;font-size:13px;\">({})</span>",
                    esc_html(url)
                ));
            }
            i += 1 + rb + 2 + rp + 1;
            continue;
        }
        // Bare URL: https://... or http://...
        if raw[i..].starts_with("https://") || raw[i..].starts_with("http://") {
            let mut end = i;
            while end < bytes.len() {
                let ch = raw[end..].chars().next().unwrap();
                if ch.is_whitespace() || matches!(ch, ')' | '）' | '，' | '。' | '；' | '<' | '>') {
                    break;
                }
                end += ch.len_utf8();
            }
            let url = &raw[i..end];
            out.push_str(&format!(
                "<span style=\"color:{accent};word-break:break-all;\">{}</span>",
                esc_html(url)
            ));
            i = end;
            continue;
        }
        let ch = raw[i..].chars().next().unwrap();
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
        i += ch.len_utf8();
    }
    out
}

/// Convert Markdown into clean WeChat Official Account inline-styled HTML.
/// Preserves `[[IMG0]]` placeholders (either standalone lines or `![alt]([[IMG0]])`).
pub fn markdown_to_wechat_html(md: &str, theme_color: &str, footer_note: &str) -> String {
    let accent = sanitize_color(theme_color);
    let mut blocks = Vec::new();
    let mut in_code = false;
    let mut code_lines: Vec<String> = Vec::new();
    let mut quote_lines: Vec<String> = Vec::new();

    let flush_quote = |ql: &mut Vec<String>, out: &mut Vec<String>| {
        if ql.is_empty() {
            return;
        }
        let body = ql
            .iter()
            .map(|l| render_inline(l, accent))
            .collect::<Vec<_>>()
            .join("<br/>");
        out.push(format!(
            "<section style=\"background:#f7f8fa;border-left:4px solid {accent};padding:12px 15px;margin:14px 0;border-radius:0 8px 8px 0;color:#4b5563;font-size:14px;line-height:1.8;\">{body}</section>"
        ));
        ql.clear();
    };

    for raw_line in md.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            flush_quote(&mut quote_lines, &mut blocks);
            if in_code {
                let code_html = esc_html(&code_lines.join("\n"));
                blocks.push(format!(
                    "<section style=\"background:#111827;color:#e5e7eb;padding:14px 16px;border-radius:8px;margin:14px 0;font-size:13px;line-height:1.65;font-family:Menlo,Consolas,monospace;white-space:pre-wrap;word-break:break-all;\">{code_html}</section>"
                ));
                code_lines.clear();
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_lines.push(raw_line.to_string());
            continue;
        }
        if trimmed.is_empty() {
            flush_quote(&mut quote_lines, &mut blocks);
            continue;
        }
        if let Some(q) = trimmed.strip_prefix('>') {
            quote_lines.push(q.trim().to_string());
            continue;
        }
        flush_quote(&mut quote_lines, &mut blocks);

        // Skip top-level H1 (already in WeChat title field)
        if trimmed.starts_with("# ") {
            continue;
        }
        if let Some(h2) = trimmed.strip_prefix("## ") {
            blocks.push(format!(
                "<section style=\"margin:24px 0 12px;padding-left:12px;border-left:4px solid {accent};font-size:17px;font-weight:700;color:#111827;line-height:1.45;\">{}</section>",
                render_inline(h2.trim(), accent)
            ));
            continue;
        }
        if let Some(h3) = trimmed.strip_prefix("### ") {
            blocks.push(format!(
                "<p style=\"margin:18px 0 8px;font-size:16px;font-weight:700;color:#1f2937;line-height:1.5;\">{}</p>",
                render_inline(h3.trim(), accent)
            ));
            continue;
        }
        if trimmed == "---" || trimmed == "***" {
            blocks.push(
                "<section style=\"border-top:1px solid #e5e7eb;margin:20px 0;\"></section>"
                    .to_string(),
            );
            continue;
        }
        // Standalone image placeholder: [[IMG0]] or ![caption]([[IMG0]])
        if trimmed.starts_with("[[") && trimmed.ends_with("]]") {
            blocks.push(format!(
                "<p style=\"margin:16px 0;text-align:center;\"><img src=\"{trimmed}\" style=\"width:100%;display:block;border-radius:8px;\"/></p>"
            ));
            continue;
        }
        if trimmed.starts_with("![")
            && let Some(mid) = trimmed.find("](")
            && trimmed.ends_with(')')
        {
            let cap = &trimmed[2..mid];
            let src = &trimmed[mid + 2..trimmed.len() - 1];
            let cap_html = if cap.trim().is_empty() {
                String::new()
            } else {
                format!(
                    "<span style=\"display:block;margin-top:6px;font-size:12px;color:#8c8c8c;\">{}</span>",
                    esc_html(cap.trim())
                )
            };
            blocks.push(format!(
                "<p style=\"margin:16px 0;text-align:center;\"><img src=\"{}\" style=\"width:100%;display:block;border-radius:8px;\"/>{cap_html}</p>",
                esc_html(src.trim())
            ));
            continue;
        }
        // Unordered bullet
        if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            blocks.push(format!(
                "<p style=\"margin:8px 0;padding-left:14px;font-size:15px;line-height:1.85;color:#262626;\"><span style=\"color:{accent};font-weight:700;margin-right:6px;\">•</span>{}</p>",
                render_inline(item.trim(), accent)
            ));
            continue;
        }
        // Regular paragraph
        blocks.push(format!(
            "<p style=\"margin:12px 0;font-size:15px;line-height:1.88;color:#262626;letter-spacing:0.3px;\">{}</p>",
            render_inline(trimmed, accent)
        ));
    }
    flush_quote(&mut quote_lines, &mut blocks);

    if !footer_note.trim().is_empty() {
        blocks.push(format!(
            "<section style=\"margin-top:26px;padding-top:14px;border-top:1px solid #eceef2;color:#8c8c8c;font-size:13px;line-height:1.7;\">{}</section>",
            esc_html(footer_note.trim())
        ));
    }

    format!(
        "<section style=\"padding:6px 4px;font-family:-apple-system,BlinkMacSystemFont,'PingFang SC','Hiragino Sans GB','Microsoft YaHei',sans-serif;\">{}</section>",
        blocks.join("")
    )
}

/// Replace `[[KEY]]` placeholders in WeChat HTML with uploaded `mmbiz` URLs and verify none remain.
pub fn replace_image_placeholders(html: &str, urls: &HashMap<String, String>) -> Result<String> {
    let mut out = html.to_string();
    for (k, url) in urls {
        let token = format!("[[{k}]]");
        out = out.replace(&token, url);
    }
    if let Some(start) = out.find("[[IMG")
        && let Some(end) = out[start..].find("]]")
    {
        let leftover = &out[start..start + end + 2];
        bail!("正文中存在未替换的图片占位符：{leftover}（请通过 images 参数提供对应图片路径）");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_markdown_to_wechat_html_without_anchor_tags_and_replaces_placeholders() {
        let md = "# 标题跳过\n\n## 第一节\n\n这是**加粗**和 `代码`，访问 [Aginx](https://aginx.net) 或 https://diting.aginx.net。\n\n> 一句引言\n\n- 要点一\n\n![架构图]([[IMG0]])\n";
        let html = markdown_to_wechat_html(md, "#2563eb", "白泽公众号助手排版");
        assert!(!html.contains("<a "), "WeChat HTML must not contain <a href>");
        assert!(html.contains("border-left:4px solid #2563eb"));
        assert!(html.contains("<strong"));
        assert!(html.contains("[[IMG0]]"));

        // Negative: unreplaced placeholder must error
        assert!(replace_image_placeholders(&html, &HashMap::new()).is_err());

        // Positive: replacement succeeds cleanly
        let mut urls = HashMap::new();
        urls.insert("IMG0".into(), "https://mmbiz.qpic.cn/test.png".into());
        let final_html = replace_image_placeholders(&html, &urls).unwrap();
        assert!(final_html.contains("https://mmbiz.qpic.cn/test.png"));
        assert!(!final_html.contains("[[IMG0]]"));
    }
}
