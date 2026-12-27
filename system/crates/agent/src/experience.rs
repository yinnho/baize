//! Harness²-inspired positive/negative Experience Library under `/home/experience/` (D19).
//!
//! - `log.jsonl`: append-only structured records of winning strategies (`positive`)
//!   and failure pitfalls (`negative`).
//! - `EXPERIENCE.md`: derived human/agent-readable digest rebuilt from `log.jsonl`.
//! - Every field is scrubbed with `redact_secrets` before persistence so credentials
//!   never enter the evolvable Harness tree.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::session::redact_secrets;

const MAX_PROMPT_ENTRIES: usize = 8;
const MAX_PROMPT_BYTES: usize = 3072;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExperienceOutcome {
    Positive,
    Negative,
}

impl ExperienceOutcome {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "positive" | "win" | "ok" => Ok(Self::Positive),
            "negative" | "fail" | "pitfall" => Ok(Self::Negative),
            other => bail!("invalid experience outcome '{other}' (expected 'positive' or 'negative')"),
        }
    }

    pub fn symbol(&self) -> &'static str {
        match self {
            Self::Positive => "✓",
            Self::Negative => "✗",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExperienceEntry {
    pub id: String,
    pub ts: String,
    pub domain: String,
    pub outcome: ExperienceOutcome,
    pub task: String,
    pub lesson: String,
    pub action: String,
    pub source: String,
}

pub struct ExperienceStore;

impl ExperienceStore {
    pub fn dir(home_dir: &Path) -> PathBuf {
        home_dir.join("experience")
    }

    pub fn log_path(home_dir: &Path) -> PathBuf {
        Self::dir(home_dir).join("log.jsonl")
    }

    pub fn markdown_path(home_dir: &Path) -> PathBuf {
        Self::dir(home_dir).join("EXPERIENCE.md")
    }

    /// Append a secret-redacted positive or negative experience entry and rebuild `EXPERIENCE.md`.
    pub fn record(
        home_dir: &Path,
        domain: &str,
        outcome: ExperienceOutcome,
        task: &str,
        lesson: &str,
        action: &str,
        source: &str,
    ) -> Result<ExperienceEntry> {
        let dir = Self::dir(home_dir);
        fs::create_dir_all(&dir)?;

        let clean_domain = sanitize_domain(domain);
        let clean_task = redact_secrets(task).trim().to_string();
        let clean_lesson = redact_secrets(lesson).trim().to_string();
        let clean_action = redact_secrets(action).trim().to_string();

        if clean_lesson.is_empty() {
            bail!("experience lesson must be non-empty");
        }

        let entry = ExperienceEntry {
            id: format!("exp-{}", Utc::now().format("%Y%m%dT%H%M%S%.3fZ")),
            ts: Utc::now().to_rfc3339(),
            domain: clean_domain,
            outcome,
            task: clean_task,
            lesson: clean_lesson,
            action: clean_action,
            source: source.trim().to_string(),
        };

        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(Self::log_path(home_dir))?;
        writeln!(f, "{}", serde_json::to_string(&entry)?)?;

        Self::rebuild_markdown(home_dir)?;
        Ok(entry)
    }

    /// Read all recorded experiences in chronological order.
    pub fn load_all(home_dir: &Path) -> Vec<ExperienceEntry> {
        let p = Self::log_path(home_dir);
        let Ok(f) = fs::File::open(p) else {
            return Vec::new();
        };
        BufReader::new(f)
            .lines()
            .map_while(Result::ok)
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str::<ExperienceEntry>(&l).ok())
            .collect()
    }

    /// Search experiences by optional domain and keyword query (newest first).
    pub fn search(
        home_dir: &Path,
        query: &str,
        domain: Option<&str>,
        limit: usize,
    ) -> Vec<ExperienceEntry> {
        let q = query.trim().to_ascii_lowercase();
        let dom = domain.map(|d| d.trim().to_ascii_lowercase());
        let mut all = Self::load_all(home_dir);
        all.reverse();

        all.into_iter()
            .filter(|e| {
                if let Some(d) = &dom {
                    if !d.is_empty() && e.domain.to_ascii_lowercase() != *d {
                        return false;
                    }
                }
                if q.is_empty() {
                    return true;
                }
                let hay = format!(
                    "{} {} {} {}",
                    e.domain, e.task, e.lesson, e.action
                )
                .to_ascii_lowercase();
                q.split_whitespace().all(|tok| hay.contains(tok))
            })
            .take(limit)
            .collect()
    }

    /// Select relevant positive/negative experience entries to inject into a workspace prompt.
    /// Matches entries for `agent_id` or `"global"` (plus `"system"` when agent is `"system"`),
    /// newest first, capped in both count and byte budget.
    pub fn format_for_prompt(home_dir: &Path, agent_id: &str) -> Option<String> {
        let mut all = Self::load_all(home_dir);
        if all.is_empty() {
            return None;
        }
        all.reverse();

        let relevant: Vec<ExperienceEntry> = all
            .into_iter()
            .filter(|e| {
                e.domain.eq_ignore_ascii_case(agent_id)
                    || e.domain.eq_ignore_ascii_case("global")
            })
            .take(MAX_PROMPT_ENTRIES)
            .collect();

        if relevant.is_empty() {
            return None;
        }

        let mut out = String::new();
        for e in relevant {
            let line = if e.action.is_empty() {
                format!("- [{} {}] {} — {}\n", e.outcome.symbol(), e.domain, e.task, e.lesson)
            } else {
                format!(
                    "- [{} {}] {} — {} (建议: {})\n",
                    e.outcome.symbol(),
                    e.domain,
                    e.task,
                    e.lesson,
                    e.action
                )
            };
            if out.len() + line.len() > MAX_PROMPT_BYTES {
                break;
            }
            out.push_str(&line);
        }

        if out.is_empty() {
            None
        } else {
            Some(out.trim_end().to_string())
        }
    }

    /// Rebuild derived `/home/experience/EXPERIENCE.md` grouped by domain.
    pub fn rebuild_markdown(home_dir: &Path) -> Result<()> {
        let entries = Self::load_all(home_dir);
        let mut by_domain: BTreeMap<String, Vec<ExperienceEntry>> = BTreeMap::new();
        for e in entries {
            by_domain.entry(e.domain.clone()).or_default().push(e);
        }

        let mut md = String::from(
            "# EXPERIENCE — 正负经验库（自动派生，勿手编）\n\n> 记录有效策略（✓）与踩坑教训（✗），供任务级自适应与离线进化消费。\n\n",
        );

        for (dom, mut list) in by_domain {
            list.reverse();
            md.push_str(&format!("## {dom}\n\n"));
            for e in list.into_iter().take(20) {
                md.push_str(&format!(
                    "- **{}** `{}` ({}) — {}",
                    e.outcome.symbol(),
                    e.task,
                    e.source,
                    e.lesson
                ));
                if !e.action.is_empty() {
                    md.push_str(&format!("；建议：{}", e.action));
                }
                md.push('\n');
            }
            md.push('\n');
        }

        let path = Self::markdown_path(home_dir);
        let tmp = path.with_extension("md.tmp");
        fs::write(&tmp, md)?;
        fs::rename(tmp, path)?;
        Ok(())
    }
}

fn sanitize_domain(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "global".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_all_handles_valid_and_corrupt_utf8_without_hanging() {
        let dir = std::env::temp_dir().join(format!("baize-exp-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("experience")).unwrap();

        let e = ExperienceEntry {
            id: "e1".into(),
            ts: "2026-12-27T00:00:00Z".into(),
            domain: "net".into(),
            task: "wifi".into(),
            outcome: ExperienceOutcome::Positive,
            lesson: "ok".into(),
            action: "".into(),
            source: "test".into(),
        };
        let mut raw = serde_json::to_vec(&e).unwrap();
        raw.push(b'\n');
        // Negative: inject invalid UTF-8 line — must terminate cleanly without looping forever
        raw.extend_from_slice(&[0xFF, 0xFE, b'\n']);
        fs::write(ExperienceStore::log_path(&dir), &raw).unwrap();

        let loaded = ExperienceStore::load_all(&dir);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "e1");
        let _ = fs::remove_dir_all(&dir);
    }
}
