//! Autonomous Research state (D19 Knife 3 — internalizes `aginx-research`).
//!
//! Enforces three architectural guardrails:
//! 1. Foreground Preemption: checks `PreemptSignal` before and during rounds so
//!    foreground `React` prompts from Phone/Terminal/Channels immediately take priority.
//! 2. Independent Daily Budget Gate (`/home/research/budget.json`): strictly capped
//!    by `policy.daily_research_budget`, never starving foreground chat.
//! 3. Layered Storage: raw notes & citations live under `/home/research/<topic>/`
//!    (searchable via `research_search`), never polluting `/home/knowledge/` directly.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::brain::BrainClient;
use crate::session::{append_quality, QualityRecord};
use crate::workspace::Workspace;

/// Shared foreground-activity counter. Any value > 0 preempts background research.
#[derive(Debug, Clone, Default)]
pub struct PreemptSignal {
    fg_active: Arc<AtomicUsize>,
}

impl PreemptSignal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn enter_foreground(&self) -> ForegroundGuard {
        self.fg_active.fetch_add(1, Ordering::SeqCst);
        ForegroundGuard {
            fg_active: Arc::clone(&self.fg_active),
        }
    }

    pub fn is_preempted(&self) -> bool {
        self.fg_active.load(Ordering::SeqCst) > 0
    }
}

pub struct ForegroundGuard {
    fg_active: Arc<AtomicUsize>,
}

impl Drop for ForegroundGuard {
    fn drop(&mut self) {
        self.fg_active.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchBudgetState {
    pub date: String,
    pub rounds_used: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchItem {
    pub topic: String,
    pub question: String,
    pub source: String, // "agenda" | "knowledge_gap"
    #[serde(default)]
    pub depth: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchNote {
    pub id: String,
    pub ts: String,
    pub topic: String,
    pub question: String,
    pub summary: String,
    pub citations: Vec<String>,
    pub model: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResearchStop {
    Completed,
    Preempted,
    BudgetExhausted,
    NoAgenda,
}

#[derive(Debug, Clone)]
pub struct ResearchRunReport {
    pub stop: ResearchStop,
    pub rounds_executed: u64,
    pub notes_written: usize,
    pub budget_used_today: u64,
    pub budget_limit: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct AgendaFile {
    #[serde(default)]
    question: Vec<String>,
}

pub struct ResearchEngine;

impl ResearchEngine {
    pub fn root_dir(home_dir: &Path) -> PathBuf {
        home_dir.join("research")
    }

    pub fn budget_path(home_dir: &Path) -> PathBuf {
        Self::root_dir(home_dir).join("budget.json")
    }

    /// Read today's budget state (auto-resets on a new UTC date).
    pub fn load_budget(home_dir: &Path) -> ResearchBudgetState {
        let today = Utc::now().format("%Y-%m-%d").to_string();
        if let Ok(raw) = fs::read_to_string(Self::budget_path(home_dir)) {
            if let Ok(st) = serde_json::from_str::<ResearchBudgetState>(&raw) {
                if st.date == today {
                    return st;
                }
            }
        }
        ResearchBudgetState {
            date: today,
            rounds_used: 0,
        }
    }

    fn save_budget(home_dir: &Path, st: &ResearchBudgetState) -> Result<()> {
        let dir = Self::root_dir(home_dir);
        fs::create_dir_all(&dir)?;
        let tmp = dir.join("budget.json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(st)?)?;
        fs::rename(tmp, Self::budget_path(home_dir))?;
        Ok(())
    }

    /// Collect pending research items from:
    /// 1. `/home/research/<topic>/agenda.toml` (explicit research topics)
    /// 2. `/home/knowledge/*.md` with frontmatter `type: gap` (nightly-discovered knowledge gaps)
    pub fn collect_agenda(home_dir: &Path, topic_filter: Option<&str>) -> Vec<ResearchItem> {
        let mut items = Vec::new();

        // 1. Explicit research topic folders
        let rdir = Self::root_dir(home_dir);
        if let Ok(rd) = fs::read_dir(&rdir) {
            let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs.sort();
            for d in dirs {
                let Some(topic) = d.file_name().and_then(|s| s.to_str()).map(String::from) else {
                    continue;
                };
                if let Some(f) = topic_filter {
                    if f != topic {
                        continue;
                    }
                }
                let agenda_path = d.join("agenda.toml");
                if let Ok(raw) = fs::read_to_string(&agenda_path) {
                    if let Ok(af) = toml::from_str::<AgendaFile>(&raw) {
                        for q in af.question {
                            let q = q.trim();
                            if !q.is_empty() {
                                items.push(ResearchItem {
                                    topic: topic.clone(),
                                    question: q.to_string(),
                                    source: "agenda".to_string(),
                                    depth: 0,
                                });
                            }
                        }
                    }
                }
            }
        }

        // 2. Knowledge gaps (`type: gap` under `/home/knowledge/*.md`)
        if topic_filter.is_none() || topic_filter == Some("gaps") {
            let kdir = home_dir.join("knowledge");
            if let Ok(rd) = fs::read_dir(&kdir) {
                let mut files: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
                    .collect();
                files.sort();
                for f in files {
                    if let Ok(raw) = fs::read_to_string(&f) {
                        if let Some(gap_q) = extract_gap_question(&raw) {
                            items.push(ResearchItem {
                                topic: "gaps".to_string(),
                                question: gap_q,
                                source: "knowledge_gap".to_string(),
                                depth: 0,
                            });
                        }
                    }
                }
            }
        }

        items
    }

    /// Execute up to `max_rounds` autonomous research rounds respecting preemption & daily budget.
    pub async fn run_rounds(
        brain: &BrainClient,
        ws: &Workspace,
        preempt: &PreemptSignal,
        topic_filter: Option<&str>,
        max_rounds: u64,
    ) -> Result<ResearchRunReport> {
        let limit = ws.policy.daily_research_budget;
        let mut budget = Self::load_budget(&ws.home_dir);

        if preempt.is_preempted() {
            return Ok(ResearchRunReport {
                stop: ResearchStop::Preempted,
                rounds_executed: 0,
                notes_written: 0,
                budget_used_today: budget.rounds_used,
                budget_limit: limit,
            });
        }
        if budget.rounds_used >= limit {
            return Ok(ResearchRunReport {
                stop: ResearchStop::BudgetExhausted,
                rounds_executed: 0,
                notes_written: 0,
                budget_used_today: budget.rounds_used,
                budget_limit: limit,
            });
        }

        let agenda = Self::collect_agenda(&ws.home_dir, topic_filter);
        if agenda.is_empty() {
            return Ok(ResearchRunReport {
                stop: ResearchStop::NoAgenda,
                rounds_executed: 0,
                notes_written: 0,
                budget_used_today: budget.rounds_used,
                budget_limit: limit,
            });
        }

        let mut executed = 0u64;
        let mut written = 0usize;

        for item in agenda.into_iter().take(max_rounds as usize) {
            if preempt.is_preempted() {
                return Ok(ResearchRunReport {
                    stop: ResearchStop::Preempted,
                    rounds_executed: executed,
                    notes_written: written,
                    budget_used_today: budget.rounds_used,
                    budget_limit: limit,
                });
            }
            if budget.rounds_used >= limit {
                return Ok(ResearchRunReport {
                    stop: ResearchStop::BudgetExhausted,
                    rounds_executed: executed,
                    notes_written: written,
                    budget_used_today: budget.rounds_used,
                    budget_limit: limit,
                });
            }

            let started = Instant::now();
            let msgs = vec![
                json!({
                    "role": "system",
                    "content": format!(
                        "{}\n\n你处于后台探索态(Research)。请针对给定研究课题产出精炼、带依据的中文研究笔记，不要编造不存在的出处。",
                        ws.system_prompt
                    )
                }),
                json!({
                    "role": "user",
                    "content": format!("课题: {}\n问题: {}\n请给出结构化结论与关键要点。", item.topic, item.question)
                }),
            ];

            let model_tag = ws.policy.synth_model.clone();
            let resp = brain
                .stream_chat(&msgs, &[], Some(&model_tag), |_| {})
                .await
                .with_context(|| format!("research synthesis failed for topic '{}'", item.topic))?;

            let note = ResearchNote {
                id: format!("res-{}", Utc::now().format("%Y%m%dT%H%M%S%.3fZ")),
                ts: Utc::now().to_rfc3339(),
                topic: item.topic.clone(),
                question: item.question.clone(),
                summary: resp.content.trim().to_string(),
                citations: extract_urls(&resp.content),
                model: model_tag.clone(),
            };
            Self::append_note(&ws.home_dir, &note)?;

            budget.rounds_used += 1;
            Self::save_budget(&ws.home_dir, &budget)?;
            executed += 1;
            written += 1;

            let _ = append_quality(
                &ws.home_dir,
                &QualityRecord {
                    ts: Utc::now().to_rfc3339(),
                    agent_id: ws.agent_id.clone(),
                    conv_key: format!("research:{}", item.topic),
                    mode: "research".to_string(),
                    model: model_tag,
                    steps: 1,
                    ok: !note.summary.is_empty(),
                    tool_errors: 0,
                    stop_reason: resp.finish_reason.unwrap_or_else(|| "stop".to_string()),
                    duration_ms: started.elapsed().as_millis() as u64,
                    prompt_tokens: resp.usage.as_ref().map(|u| u.prompt_tokens).unwrap_or(0),
                    completion_tokens: resp
                        .usage
                        .as_ref()
                        .map(|u| u.completion_tokens)
                        .unwrap_or(0),
                    ui_reloaded: false,
                },
            );
        }

        Ok(ResearchRunReport {
            stop: ResearchStop::Completed,
            rounds_executed: executed,
            notes_written: written,
            budget_used_today: budget.rounds_used,
            budget_limit: limit,
        })
    }

    pub fn append_note(home_dir: &Path, note: &ResearchNote) -> Result<()> {
        let dir = Self::root_dir(home_dir).join(&note.topic);
        fs::create_dir_all(&dir)?;
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("notes.jsonl"))?;
        writeln!(f, "{}", serde_json::to_string(note)?)?;
        Ok(())
    }

    /// Search accumulated research notes on demand (keeps raw notes out of default system prompt).
    pub fn search_notes(
        home_dir: &Path,
        query: &str,
        topic: Option<&str>,
        limit: usize,
    ) -> Vec<ResearchNote> {
        let q = query.trim().to_ascii_lowercase();
        let rdir = Self::root_dir(home_dir);
        let Ok(rd) = fs::read_dir(&rdir) else {
            return Vec::new();
        };

        let mut all = Vec::new();
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let tname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if let Some(tf) = topic {
                if !tf.is_empty() && tf != tname {
                    continue;
                }
            }
            let notes_file = p.join("notes.jsonl");
            if let Ok(f) = fs::File::open(notes_file) {
                for line in BufReader::new(f).lines().map_while(Result::ok) {
                    if let Ok(n) = serde_json::from_str::<ResearchNote>(&line) {
                        all.push(n);
                    }
                }
            }
        }
        all.reverse();
        all.into_iter()
            .filter(|n| {
                if q.is_empty() {
                    return true;
                }
                let hay = format!("{} {} {}", n.topic, n.question, n.summary).to_ascii_lowercase();
                q.split_whitespace().all(|tok| hay.contains(tok))
            })
            .take(limit)
            .collect()
    }
}

fn extract_gap_question(md: &str) -> Option<String> {
    let mut lines = md.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let mut is_gap = false;
    let mut desc = None;
    let mut name = None;
    for l in lines {
        let t = l.trim();
        if t == "---" {
            break;
        }
        if let Some(v) = t.strip_prefix("type:") {
            if v.trim().eq_ignore_ascii_case("gap") {
                is_gap = true;
            }
        } else if let Some(v) = t.strip_prefix("description:") {
            desc = Some(v.trim().to_string());
        } else if let Some(v) = t.strip_prefix("name:") {
            name = Some(v.trim().to_string());
        }
    }
    if is_gap {
        desc.filter(|s| !s.is_empty()).or(name)
    } else {
        None
    }
}

fn extract_urls(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter(|w| w.starts_with("http://") || w.starts_with("https://"))
        .map(|w| w.trim_end_matches(&[',', '.', ')', ']', ';', '。', '，'][..]).to_string())
        .collect()
}
