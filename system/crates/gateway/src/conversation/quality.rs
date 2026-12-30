//! 刀C：质量账本 quality.jsonl（append-only）
//!
//! `{agent, task_class, ok, duration_ms, cost_usd, ts}`——「质量高就一直
//! 把这种活给他干」的底账。信号喂研究线；evolve 后接管。

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityRecord {
    pub agent: String,
    pub task_class: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    pub ts: String,
}

pub fn quality_path() -> PathBuf {
    crate::config::data_dir().join("quality.jsonl")
}

pub fn record(rec: &QualityRecord) {
    let path = quality_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) else {
        tracing::warn!(path = %path.display(), "quality.jsonl open failed");
        return;
    };
    match serde_json::to_string(rec) {
        Ok(line) => {
            if let Err(e) = writeln!(f, "{line}") {
                tracing::warn!(error = %e, "quality.jsonl write failed");
            }
        }
        Err(e) => tracing::warn!(error = %e, "quality record serialize failed"),
    }
}

pub fn record_turn(
    agent: &str,
    task_class: &str,
    ok: bool,
    duration_ms: Option<u64>,
    cost_usd: Option<f64>,
) {
    record(&QualityRecord {
        agent: agent.to_string(),
        task_class: task_class.to_string(),
        ok,
        duration_ms,
        cost_usd,
        ts: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_jsonl_lines() {
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: test-only env isolation via AGINX_DATA_DIR
        std::env::set_var("AGINX_DATA_DIR", dir.path());
        record_turn("claude", "chat", true, Some(1200), Some(0.01));
        record_turn("grok", "chat", false, Some(500), None);
        let raw = std::fs::read_to_string(quality_path()).unwrap();
        let lines: Vec<_> = raw.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("claude"));
        assert!(lines[1].contains("\"ok\":false"));
        std::env::remove_var("AGINX_DATA_DIR");
    }
}
