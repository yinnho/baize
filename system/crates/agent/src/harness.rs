//! Harness-as-File-Tree manager: evolvable whitelist, immutable budget guard,
//! atomic snapshots under `/home/harnesses/snapshots/`, and one-shot rollback (D19).
//!
//! Combines Google Harness²'s file-tree representation with aginx-research's
//! battle-tested safety invariants (whitelist-only edits, budget-key protection,
//! snapshot-before-mutate, parent-chain rollback).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};

/// Top-level files and directories under `/home` that belong to the evolvable Harness surface.
const WHITELIST_FILES: &[&str] = &["AGENTS.md", "policy.toml"];
const WHITELIST_DIRS: &[&str] = &["workflows", "ui", "policies", "experience"];

/// Budget keys in `policy.toml` that evolution MUST NEVER mutate automatically.
const PROTECTED_BUDGET_KEYS: &[&str] = &[
    "daily_research_budget",
    "daily_evolve_accept_limit",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotMeta {
    pub id: String,
    pub parent_id: Option<String>,
    pub ts: String,
    pub reason: String,
    pub files: Vec<String>,
}

pub struct HarnessManager;

impl HarnessManager {
    pub fn harnesses_dir(home_dir: &Path) -> PathBuf {
        home_dir.join("harnesses")
    }

    pub fn snapshots_dir(home_dir: &Path) -> PathBuf {
        Self::harnesses_dir(home_dir).join("snapshots")
    }

    pub fn current_pointer_path(home_dir: &Path) -> PathBuf {
        Self::harnesses_dir(home_dir).join("current")
    }

    pub fn current_snapshot_id(home_dir: &Path) -> Option<String> {
        fs::read_to_string(Self::current_pointer_path(home_dir))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    /// Validate that `rel_path` is strictly inside the evolvable Harness whitelist.
    pub fn validate_whitelisted_path(rel_path: &str) -> Result<PathBuf> {
        let p = Path::new(rel_path);
        if p.is_absolute() || rel_path.trim().is_empty() {
            bail!("PermissionDenied: harness path must be relative inside /home: {rel_path}");
        }
        let mut clean = PathBuf::new();
        for comp in p.components() {
            match comp {
                Component::Normal(c) => clean.push(c),
                Component::CurDir => {}
                _ => bail!("PermissionDenied: path traversal forbidden in harness path: {rel_path}"),
            }
        }
        let clean_str = clean.to_string_lossy();
        if WHITELIST_FILES.contains(&clean_str.as_ref()) {
            return Ok(clean);
        }
        if let Some(first) = clean.components().next().and_then(|c| c.as_os_str().to_str()) {
            if WHITELIST_DIRS.contains(&first) {
                return Ok(clean);
            }
        }
        bail!(
            "PermissionDenied: '{}' is outside the evolvable harness whitelist (allowed: AGENTS.md, policy.toml, workflows/, ui/, policies/, experience/)",
            clean_str
        )
    }

    /// Collect all existing files currently inside the evolvable whitelist (sorted relative paths).
    pub fn list_whitelisted_files(home_dir: &Path) -> Vec<String> {
        let mut out = Vec::new();
        for f in WHITELIST_FILES {
            if home_dir.join(f).is_file() {
                out.push((*f).to_string());
            }
        }
        for d in WHITELIST_DIRS {
            let dir = home_dir.join(d);
            if dir.is_dir() {
                collect_recursive(home_dir, &dir, &mut out);
            }
        }
        out.sort();
        out
    }

    /// Create an immutable snapshot of all whitelisted Harness files and advance `current`.
    pub fn snapshot(home_dir: &Path, reason: &str) -> Result<SnapshotMeta> {
        let parent_id = Self::current_snapshot_id(home_dir);
        let base_id = Utc::now().format("%Y%m%dT%H%M%S%.3fZ").to_string();
        let snaps_dir = Self::snapshots_dir(home_dir);
        fs::create_dir_all(&snaps_dir)?;

        // Ensure unique id even if two snapshots happen in the same millisecond
        let mut id = base_id.clone();
        let mut suffix = 1u32;
        while snaps_dir.join(&id).exists() {
            id = format!("{base_id}-{suffix}");
            suffix += 1;
        }

        let snap_dir = snaps_dir.join(&id);
        let tree_dir = snap_dir.join("tree");
        fs::create_dir_all(&tree_dir)?;

        let files = Self::list_whitelisted_files(home_dir);
        for rel in &files {
            let src = home_dir.join(rel);
            let dst = tree_dir.join(rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&src, &dst)
                .with_context(|| format!("failed to snapshot {}", src.display()))?;
        }

        let meta = SnapshotMeta {
            id: id.clone(),
            parent_id,
            ts: Utc::now().to_rfc3339(),
            reason: reason.to_string(),
            files,
        };
        fs::write(
            snap_dir.join("meta.json"),
            serde_json::to_string_pretty(&meta)?,
        )?;
        write_current_pointer(home_dir, &id)?;
        Ok(meta)
    }

    /// List all snapshots ordered oldest-to-newest.
    pub fn list_snapshots(home_dir: &Path) -> Vec<SnapshotMeta> {
        let snaps_dir = Self::snapshots_dir(home_dir);
        let Ok(rd) = fs::read_dir(snaps_dir) else {
            return Vec::new();
        };
        let mut metas = Vec::new();
        for entry in rd.flatten() {
            let meta_path = entry.path().join("meta.json");
            if let Ok(raw) = fs::read_to_string(meta_path) {
                if let Ok(m) = serde_json::from_str::<SnapshotMeta>(&raw) {
                    metas.push(m);
                }
            }
        }
        metas.sort_by(|a, b| a.id.cmp(&b.id));
        metas
    }

    /// Safely mutate a single whitelisted Harness file:
    /// 1. Verifies whitelist boundary.
    /// 2. Validates TOML syntax (if `.toml`) and protects immutable budget keys in `policy.toml`.
    /// 3. Captures a pre-change baseline snapshot (if no snapshot exists yet) or before writing.
    /// 4. Writes atomically and records a post-change snapshot.
    pub fn apply_change(
        home_dir: &Path,
        rel_path: &str,
        new_content: &str,
        reason: &str,
    ) -> Result<SnapshotMeta> {
        let clean = Self::validate_whitelisted_path(rel_path)?;
        let clean_str = clean.to_string_lossy().to_string();

        if clean_str.ends_with(".toml") {
            let new_toml: toml::Value = toml::from_str(new_content)
                .map_err(|e| anyhow!("invalid TOML for harness file '{clean_str}': {e}"))?;

            // Hard guard: never allow automatic mutation of protected budget keys in policy.toml
            if clean_str == "policy.toml" || clean_str.ends_with("/policy.toml") {
                check_budget_keys_unchanged(&home_dir.join(&clean), &new_toml)?;
            }
        }

        // Ensure a pre-change snapshot exists so rollback always has the prior state.
        if Self::current_snapshot_id(home_dir).is_none() {
            Self::snapshot(home_dir, "pre-change baseline")?;
        }

        let target = home_dir.join(&clean);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = target.with_extension("harness.tmp");
        fs::write(&tmp, new_content)?;
        fs::rename(&tmp, &target)?;

        Self::snapshot(home_dir, reason)
    }

    /// Roll back `/home`'s whitelisted Harness files to `target_id` (or `current.parent_id` if None).
    pub fn rollback(home_dir: &Path, target_id: Option<&str>) -> Result<SnapshotMeta> {
        let current_id = Self::current_snapshot_id(home_dir)
            .ok_or_else(|| anyhow!("no harness snapshots exist to roll back"))?;

        let dest_id = match target_id {
            Some(id) => id.to_string(),
            None => {
                let cur_meta_raw =
                    fs::read_to_string(Self::snapshots_dir(home_dir).join(&current_id).join("meta.json"))
                        .with_context(|| format!("missing meta.json for current snapshot {current_id}"))?;
                let cur_meta: SnapshotMeta = serde_json::from_str(&cur_meta_raw)?;
                cur_meta
                    .parent_id
                    .ok_or_else(|| anyhow!("snapshot {current_id} has no parent snapshot to roll back to"))?
            }
        };

        let dest_dir = Self::snapshots_dir(home_dir).join(&dest_id);
        let dest_meta_raw = fs::read_to_string(dest_dir.join("meta.json"))
            .with_context(|| format!("snapshot '{dest_id}' not found"))?;
        let dest_meta: SnapshotMeta = serde_json::from_str(&dest_meta_raw)?;

        let dest_set: BTreeSet<String> = dest_meta.files.iter().cloned().collect();
        let current_files = Self::list_whitelisted_files(home_dir);

        // Remove whitelisted files that did not exist in the target snapshot.
        for existing in current_files {
            if !dest_set.contains(&existing) {
                let _ = fs::remove_file(home_dir.join(&existing));
            }
        }

        // Restore all files from target snapshot tree.
        let tree_dir = dest_dir.join("tree");
        for rel in &dest_meta.files {
            let src = tree_dir.join(rel);
            let dst = home_dir.join(rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&src, &dst)
                .with_context(|| format!("failed to restore {}", dst.display()))?;
        }

        write_current_pointer(home_dir, &dest_id)?;
        Ok(dest_meta)
    }
}

fn check_budget_keys_unchanged(existing_path: &Path, new_toml: &toml::Value) -> Result<()> {
    let old_toml: Option<toml::Value> = fs::read_to_string(existing_path)
        .ok()
        .and_then(|s| toml::from_str(&s).ok());

    for key in PROTECTED_BUDGET_KEYS {
        let old_val = old_toml.as_ref().and_then(|t| t.get(*key));
        let new_val = new_toml.get(*key);
        if old_val != new_val {
            bail!(
                "PermissionDenied: protected budget key '{}' cannot be modified by harness evolution",
                key
            );
        }
    }
    Ok(())
}

fn write_current_pointer(home_dir: &Path, id: &str) -> Result<()> {
    let dir = HarnessManager::harnesses_dir(home_dir);
    fs::create_dir_all(&dir)?;
    let tmp = dir.join("current.tmp");
    fs::write(&tmp, format!("{id}\n"))?;
    fs::rename(tmp, HarnessManager::current_pointer_path(home_dir))?;
    Ok(())
}

fn collect_recursive(base: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_recursive(base, &p, out);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(base) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}
