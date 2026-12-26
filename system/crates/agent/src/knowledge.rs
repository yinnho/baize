//! Native `/home/knowledge/` canonical knowledge store inside `aginx-agent`.
//!
//! Replaces the 34,000-line Gen-2 `aginx-mem` / `carrier-memory` / `carrier-types`
//! stack with direct, transparent Markdown + YAML frontmatter file operations.
//! One fact/ruling per file (`<home>/knowledge/<slug>.md`), zero SQLite lock-in.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

const MAX_READ_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone)]
pub struct KnowledgeMeta {
    pub name: String,
    pub entry_type: String,
    pub title: String,
    pub summary: String,
}

fn knowledge_dir(home_dir: &Path) -> PathBuf {
    home_dir.join("knowledge")
}

/// Strict canonical entry name validator (no path traversal, no slashes, `.md` optional).
pub fn normalize_entry_name(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("knowledge entry name cannot be empty");
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains("..") || trimmed.contains('\0') {
        bail!("PermissionDenied: invalid knowledge entry name '{trimmed}'");
    }
    let stem = trimmed.strip_suffix(".md").unwrap_or(trimmed);
    if stem.is_empty() || stem.starts_with('.') {
        bail!("PermissionDenied: invalid knowledge entry name '{trimmed}'");
    }
    Ok(format!("{stem}.md"))
}

/// Extract `type`, `title`, and a short summary from optional YAML frontmatter + body.
pub fn parse_meta(file_name: &str, content: &str) -> KnowledgeMeta {
    let mut entry_type = "fact".to_string();
    let mut title = file_name
        .strip_suffix(".md")
        .unwrap_or(file_name)
        .to_string();
    let mut body = content;

    if let Some(rest) = content.strip_prefix("---\n")
        && let Some(end) = rest.find("\n---")
    {
        let fm = &rest[..end];
        body = rest[end + 4..].trim_start();
        for line in fm.lines() {
            let Some((k, v)) = line.split_once(':') else {
                continue;
            };
            let val = v.trim().trim_matches(|c| c == '"' || c == '\'');
            match k.trim() {
                "type" if !val.is_empty() => entry_type = val.to_string(),
                "title" if !val.is_empty() => title = val.to_string(),
                _ => {}
            }
        }
    }

    let mut summary = String::new();
    for line in body.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(h) = t.strip_prefix("# ") {
            if title == file_name.strip_suffix(".md").unwrap_or(file_name) && !h.trim().is_empty() {
                title = h.trim().to_string();
            }
            continue;
        }
        if t.starts_with('#') {
            continue;
        }
        summary = t.chars().take(120).collect();
        break;
    }

    KnowledgeMeta {
        name: file_name.to_string(),
        entry_type,
        title,
        summary,
    }
}

/// List all canonical `.md` entries in `<home>/knowledge/`, sorted by filename.
pub fn list_entries(home_dir: &Path) -> Result<String> {
    let dir = knowledge_dir(home_dir);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Ok(serde_json::to_string_pretty(&json!({ "entries": [] }))?);
    };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md"))
        .collect();
    files.sort();

    let entries: Vec<Value> = files
        .into_iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_str()?.to_string();
            let raw = fs::read_to_string(&p).ok()?;
            let meta = parse_meta(&name, &raw);
            Some(json!({
                "name": meta.name,
                "type": meta.entry_type,
                "title": meta.title,
                "summary": meta.summary,
            }))
        })
        .collect();

    Ok(serde_json::to_string_pretty(&json!({
        "count": entries.len(),
        "entries": entries,
    }))?)
}

/// Read one canonical entry by name from `<home>/knowledge/`.
pub fn read_entry(home_dir: &Path, raw_name: &str) -> Result<String> {
    let file_name = normalize_entry_name(raw_name)?;
    let path = knowledge_dir(home_dir).join(&file_name);
    if !path.is_file() {
        bail!("knowledge entry '{file_name}' not found");
    }
    let content = fs::read_to_string(&path)
        .map_err(|e| anyhow!("failed to read knowledge entry '{file_name}': {e}"))?;
    Ok(baize_common::truncate_utf8_head_tail(&content, MAX_READ_BYTES))
}

/// List all owner ruling entries (`type: ruling`) with their full text so the agent obeys rulings.
pub fn list_rulings(home_dir: &Path) -> Result<String> {
    let dir = knowledge_dir(home_dir);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Ok(serde_json::to_string_pretty(&json!({ "rulings": [] }))?);
    };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md"))
        .collect();
    files.sort();

    let mut rulings = Vec::new();
    for p in files {
        let Some(name) = p.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
            continue;
        };
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        let meta = parse_meta(&name, &raw);
        if meta.entry_type == "ruling" {
            rulings.push(json!({
                "name": meta.name,
                "title": meta.title,
                "summary": meta.summary,
                "content": baize_common::truncate_utf8_head_tail(&raw, 4096),
            }));
        }
    }

    Ok(serde_json::to_string_pretty(&json!({
        "count": rulings.len(),
        "rulings": rulings,
    }))?)
}

/// Write or update a canonical knowledge entry under `<home>/knowledge/<name>.md`.
/// Enforces frontmatter `type` and requires `场景` + `钦定` sections when `type == "ruling"`.
pub fn write_entry(
    home_dir: &Path,
    raw_name: &str,
    entry_type: &str,
    content: &str,
) -> Result<String> {
    let file_name = normalize_entry_name(raw_name)?;
    let et = entry_type.trim();
    const VALID_TYPES: &[&str] = &["fact", "ruling", "gap", "preference", "procedure"];
    if !VALID_TYPES.contains(&et) {
        bail!("invalid knowledge type '{et}'; valid: {}", VALID_TYPES.join(", "));
    }
    let body = content.trim();
    if body.is_empty() {
        bail!("knowledge entry content cannot be empty");
    }
    if et == "ruling" && (!body.contains("场景") || !body.contains("钦定")) {
        bail!("ruling knowledge entry must contain both '场景' and '钦定' sections");
    }

    let final_text = if body.starts_with("---\n") {
        format!("{body}\n")
    } else {
        format!("---\ntype: {et}\n---\n\n{body}\n")
    };

    let dir = knowledge_dir(home_dir);
    fs::create_dir_all(&dir)?;
    let target = dir.join(&file_name);
    let tmp = dir.join(format!(".{file_name}.tmp"));
    fs::write(&tmp, &final_text)?;
    fs::rename(&tmp, &target)?;
    Ok(format!("saved knowledge entry {}", target.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knowledge_crud_and_ruling_validation_positive_and_negative() {
        let dir = std::env::temp_dir().join(format!("baize-agent-know-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("knowledge")).unwrap();

        // Positive 1: write fact + ruling
        write_entry(&dir, "phone-fact", "fact", "# 手机规格\nPixel 5 OLED 竖屏。").unwrap();
        write_entry(
            &dir,
            "naming-ruling",
            "ruling",
            "# 名字终裁\n## 场景\n对外命名。\n## 钦定\n一律裸名 baize。",
        )
        .unwrap();

        // Positive 2: list, read, rulings
        let listed: Value = serde_json::from_str(&list_entries(&dir).unwrap()).unwrap();
        assert_eq!(listed["count"], 2);
        let read = read_entry(&dir, "phone-fact").unwrap();
        assert!(read.contains("Pixel 5 OLED"));
        let rulings: Value = serde_json::from_str(&list_rulings(&dir).unwrap()).unwrap();
        assert_eq!(rulings["count"], 1);
        assert_eq!(rulings["rulings"][0]["name"], "naming-ruling.md");

        // Negative 1: path traversal rejected
        assert!(read_entry(&dir, "../../etc/passwd").is_err());
        assert!(write_entry(&dir, "../escape", "fact", "bad").is_err());

        // Negative 2: ruling missing 场景/钦定 rejected
        assert!(write_entry(&dir, "bad-ruling", "ruling", "只有一句话").is_err());

        // Negative 3: invalid type rejected
        assert!(write_entry(&dir, "bad-type", "bogus", "hello").is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
