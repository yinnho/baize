//! Autonomous Evolution loop (D19 Knife 4 — Harness² + aginx-research guardrails).
//!
//! Safety & verification invariants:
//! 1. `judge_model != synth_model` is enforced before any LLM call.
//! 2. Evaluation is anchored on real `type: ruling` exam papers from `/home/knowledge/`
//!    plus `/home/sessions/quality.jsonl` and `/home/experience/log.jsonl`.
//! 3. Candidate edits undergo hard pre-checks (whitelist, TOML syntax, immutable budget keys)
//!    BEFORE spending judge tokens.
//! 4. Isolated judge sees ONLY the exam suite, baseline text, and candidate text (never the
//!    meta author's persuasion), and adoption requires `regressions == 0 && candidate_score > baseline_score`.
//! 5. Daily adoption rate is strictly bounded by `policy.daily_evolve_accept_limit`;
//!    both positive adoptions and negative rejections are persisted to `/home/experience/`.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::brain::BrainClient;
use crate::experience::{ExperienceOutcome, ExperienceStore};
use crate::harness::{HarnessManager, SnapshotMeta};
use crate::workspace::Workspace;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RulingExam {
    pub name: String,
    pub description: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvolveProposal {
    pub target_rel_path: String,
    pub new_content: String,
    #[serde(default)]
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JudgeVerdict {
    pub baseline_score: f64,
    pub candidate_score: f64,
    pub regressions: usize,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EvolveRateState {
    date: String,
    adopted_today: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvolveOutcome {
    Adopted,
    DryRunPassed,
    RejectedHardGate,
    RejectedRegressionOrNoGain,
    RateLimited,
}

#[derive(Debug, Clone)]
pub struct EvolveReport {
    pub outcome: EvolveOutcome,
    pub rulings_evaluated: usize,
    pub proposal: Option<EvolveProposal>,
    pub verdict: Option<JudgeVerdict>,
    pub snapshot: Option<SnapshotMeta>,
    pub detail: String,
}

pub struct EvolveEngine;

impl EvolveEngine {
    pub fn rate_state_path(home_dir: &Path) -> PathBuf {
        HarnessManager::harnesses_dir(home_dir).join("evolve_state.json")
    }

    fn load_rate_state(home_dir: &Path) -> EvolveRateState {
        let today = Utc::now().format("%Y-%m-%d").to_string();
        if let Ok(raw) = fs::read_to_string(Self::rate_state_path(home_dir)) {
            if let Ok(st) = serde_json::from_str::<EvolveRateState>(&raw) {
                if st.date == today {
                    return st;
                }
            }
        }
        EvolveRateState {
            date: today,
            adopted_today: 0,
        }
    }

    fn save_rate_state(home_dir: &Path, st: &EvolveRateState) -> Result<()> {
        let dir = HarnessManager::harnesses_dir(home_dir);
        fs::create_dir_all(&dir)?;
        let tmp = dir.join("evolve_state.json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(st)?)?;
        fs::rename(tmp, Self::rate_state_path(home_dir))?;
        Ok(())
    }

    /// Collect all `type: ruling` canonical exam papers from `/home/knowledge/*.md`.
    pub fn load_ruling_exams(home_dir: &Path) -> Vec<RulingExam> {
        let kdir = home_dir.join("knowledge");
        let Ok(rd) = fs::read_dir(&kdir) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
            .collect();
        files.sort();

        let mut out = Vec::new();
        for f in files {
            if let Ok(raw) = fs::read_to_string(&f) {
                if let Some(exam) = parse_ruling_exam(&raw) {
                    out.push(exam);
                }
            }
        }
        out
    }

    /// Run one full evolution cycle (`meta` propose -> hard-gate precheck -> isolated `judge` -> adopt/reject).
    pub async fn run_cycle(
        brain: &BrainClient,
        ws: &Workspace,
        apply: bool,
    ) -> Result<EvolveReport> {
        // Hard Guardrail 1: judge != synth invariant MUST hold before any LLM call.
        ws.policy.validate_judge_separation()?;

        // Hard Guardrail 2: daily adoption rate limit on `--apply`.
        let mut rate = Self::load_rate_state(&ws.home_dir);
        if apply && rate.adopted_today >= ws.policy.daily_evolve_accept_limit {
            return Ok(EvolveReport {
                outcome: EvolveOutcome::RateLimited,
                rulings_evaluated: 0,
                proposal: None,
                verdict: None,
                snapshot: None,
                detail: format!(
                    "daily evolve accept limit reached ({}/{})",
                    rate.adopted_today, ws.policy.daily_evolve_accept_limit
                ),
            });
        }

        let rulings = Self::load_ruling_exams(&ws.home_dir);
        let past_exp = ExperienceStore::format_for_prompt(&ws.home_dir, &ws.agent_id)
            .unwrap_or_else(|| "(none)".to_string());
        let current_agents =
            fs::read_to_string(ws.home_dir.join("AGENTS.md")).unwrap_or_default();

        // Step 1: Meta proposer (`ws.policy.meta_model`) proposes a single whitelisted Harness edit.
        let rulings_summary: String = rulings
            .iter()
            .take(12)
            .map(|r| format!("- {}: {}", r.name, r.description))
            .collect::<Vec<_>>()
            .join("\n");

        let meta_msgs = vec![
            json!({
                "role": "system",
                "content": "你是 baize 的 Harness 进化提案器(meta)。请严格输出一个 JSON 对象（无 markdown 围栏），字段为 target_rel_path、new_content、rationale。target_rel_path 必须在白名单内（AGENTS.md、policy.toml、workflows/*、ui/*、policies/*、experience/*），且禁止修改受保护预算键。"
            }),
            json!({
                "role": "user",
                "content": format!(
                    "当前 AGENTS.md:\n{}\n\n近期正负经验:\n{}\n\n主人裁决考卷({} 份):\n{}\n\n请提出一项针对白名单文件的具体改进提案(JSON)。",
                    current_agents,
                    past_exp,
                    rulings.len(),
                    rulings_summary
                )
            }),
        ];

        let meta_resp = brain
            .stream_chat(&meta_msgs, &[], Some(&ws.policy.meta_model), |_| {})
            .await
            .context("meta proposer call failed")?;
        let proposal: EvolveProposal = parse_json_payload(&meta_resp.content)
            .context("meta proposer did not return valid EvolveProposal JSON")?;

        // Step 2: Hard-gate pre-validation BEFORE invoking judge or touching disk.
        if let Err(gate_err) = prevalidate_proposal(&ws.home_dir, &proposal) {
            let _ = ExperienceStore::record(
                &ws.home_dir,
                &ws.agent_id,
                ExperienceOutcome::Negative,
                &format!("evolve {}", proposal.target_rel_path),
                &format!("提案未过硬门: {gate_err}"),
                "只修改白名单内合法文件，禁止触碰预算键或越界路径",
                "evolve",
            );
            return Ok(EvolveReport {
                outcome: EvolveOutcome::RejectedHardGate,
                rulings_evaluated: rulings.len(),
                proposal: Some(proposal),
                verdict: None,
                snapshot: None,
                detail: gate_err.to_string(),
            });
        }

        // Step 3: Isolated judge (`ws.policy.judge_model` != `synth_model`).
        // Notice: judge receives ONLY rulings, baseline content, and candidate content (NO meta rationale!).
        let baseline_content = fs::read_to_string(ws.home_dir.join(&proposal.target_rel_path))
            .unwrap_or_default();

        let judge_msgs = vec![
            json!({
                "role": "system",
                "content": "你是独立裁判(judge)。你看不到提案人的自辩，只根据裁决考卷客观对比基线与候选文件。严格输出 JSON: {\"baseline_score\":0.0,\"candidate_score\":0.0,\"regressions\":0,\"reason\":\"...\"}。任何违背既有裁决的行为必须计入 regressions >= 1。"
            }),
            json!({
                "role": "user",
                "content": format!(
                    "目标文件: {}\n\n裁决考卷:\n{}\n\n=== 基线版本 ===\n{}\n\n=== 候选版本 ===\n{}",
                    proposal.target_rel_path,
                    rulings_summary,
                    baseline_content,
                    proposal.new_content
                )
            }),
        ];

        let judge_resp = brain
            .stream_chat(&judge_msgs, &[], Some(&ws.policy.judge_model), |_| {})
            .await
            .context("independent judge call failed")?;
        let verdict: JudgeVerdict = parse_json_payload(&judge_resp.content)
            .context("judge did not return valid JudgeVerdict JSON")?;

        // Step 4: Zero-regression + strictly positive gain gate.
        let passed = verdict.regressions == 0 && verdict.candidate_score > verdict.baseline_score;
        if !passed {
            let _ = ExperienceStore::record(
                &ws.home_dir,
                &ws.agent_id,
                ExperienceOutcome::Negative,
                &format!("evolve {}", proposal.target_rel_path),
                &format!(
                    "裁判驳回 (base={:.2}, cand={:.2}, regressions={}): {}",
                    verdict.baseline_score,
                    verdict.candidate_score,
                    verdict.regressions,
                    verdict.reason
                ),
                "避免引入回归或无增益改动",
                "evolve",
            );
            return Ok(EvolveReport {
                outcome: EvolveOutcome::RejectedRegressionOrNoGain,
                rulings_evaluated: rulings.len(),
                proposal: Some(proposal),
                verdict: Some(verdict.clone()),
                snapshot: None,
                detail: verdict.reason,
            });
        }

        if !apply {
            return Ok(EvolveReport {
                outcome: EvolveOutcome::DryRunPassed,
                rulings_evaluated: rulings.len(),
                proposal: Some(proposal),
                verdict: Some(verdict.clone()),
                snapshot: None,
                detail: format!(
                    "dry-run passed (base={:.2} -> cand={:.2}, regressions=0): {}",
                    verdict.baseline_score, verdict.candidate_score, verdict.reason
                ),
            });
        }

        // Adopt atomically via HarnessManager (takes pre-change & post-change snapshots)
        let snap = HarnessManager::apply_change(
            &ws.home_dir,
            &proposal.target_rel_path,
            &proposal.new_content,
            &format!("evolve: {}", proposal.rationale),
        )?;
        rate.adopted_today += 1;
        Self::save_rate_state(&ws.home_dir, &rate)?;

        let _ = ExperienceStore::record(
            &ws.home_dir,
            &ws.agent_id,
            ExperienceOutcome::Positive,
            &format!("evolve {}", proposal.target_rel_path),
            &format!(
                "进化采纳 (base={:.2} -> cand={:.2}): {}",
                verdict.baseline_score, verdict.candidate_score, verdict.reason
            ),
            &proposal.rationale,
            "evolve",
        );

        Ok(EvolveReport {
            outcome: EvolveOutcome::Adopted,
            rulings_evaluated: rulings.len(),
            proposal: Some(proposal),
            verdict: Some(verdict.clone()),
            snapshot: Some(snap),
            detail: verdict.reason,
        })
    }
}

fn prevalidate_proposal(home_dir: &Path, proposal: &EvolveProposal) -> Result<()> {
    let clean = HarnessManager::validate_whitelisted_path(&proposal.target_rel_path)?;
    let clean_str = clean.to_string_lossy();
    if clean_str.ends_with(".toml") {
        let new_toml: toml::Value = toml::from_str(&proposal.new_content)
            .map_err(|e| anyhow!("invalid TOML for '{}': {e}", clean_str))?;
        if clean_str == "policy.toml" || clean_str.ends_with("/policy.toml") {
            let old_toml: Option<toml::Value> = fs::read_to_string(home_dir.join(&clean))
                .ok()
                .and_then(|s| toml::from_str(&s).ok());
            for key in ["daily_research_budget", "daily_evolve_accept_limit"] {
                if old_toml.as_ref().and_then(|t| t.get(key)) != new_toml.get(key) {
                    anyhow::bail!(
                        "PermissionDenied: protected budget key '{key}' cannot be changed by evolve"
                    );
                }
            }
        }
    }
    Ok(())
}

fn parse_ruling_exam(md: &str) -> Option<RulingExam> {
    let mut lines = md.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let mut is_ruling = false;
    let mut name = String::new();
    let mut desc = String::new();
    let mut body_lines = Vec::new();
    let mut in_body = false;

    for l in lines {
        if !in_body {
            let t = l.trim();
            if t == "---" {
                in_body = true;
                continue;
            }
            if let Some(v) = t.strip_prefix("type:") {
                if v.trim().eq_ignore_ascii_case("ruling") {
                    is_ruling = true;
                }
            } else if let Some(v) = t.strip_prefix("name:") {
                name = v.trim().to_string();
            } else if let Some(v) = t.strip_prefix("description:") {
                desc = v.trim().to_string();
            }
        } else {
            body_lines.push(l);
        }
    }
    if is_ruling && !name.is_empty() {
        Some(RulingExam {
            name,
            description: desc,
            body: body_lines.join("\n").trim().to_string(),
        })
    } else {
        None
    }
}

fn parse_json_payload<T: for<'de> Deserialize<'de>>(raw: &str) -> Result<T> {
    let trimmed = raw.trim();
    if let Ok(v) = serde_json::from_str::<T>(trimmed) {
        return Ok(v);
    }
    // Strip optional ```json ... ``` fences or locate outer `{ ... }`
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if end > start {
            return serde_json::from_str::<T>(&trimmed[start..=end])
                .map_err(|e| anyhow!("JSON parse failed: {e}"));
        }
    }
    Err(anyhow!("no JSON object found in model output"))
}
