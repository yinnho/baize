//! Jailed OS-level host RPC handlers for the 4 Research Project mini-apps:
//! - `duanju`     → `/home/research/duanju`     (短剧研究)
//! - `taishigong` → `/home/research/taishigong` (太史公)
//! - `shenhua`    → `/home/research/baize`      (白泽神话)
//! - `bencao`     → `/home/research/qujiu`      (本草研究)
//!
//! Each project is an independent mini-app with strict session ACLs (`app-<id>`),
//! live SQLite progress inspection (`?mode=ro`), archive search & full-text reader,
//! custom question queueing, instant Pause/Resume (`program.md` <-> `program.md.off`
//! + targeted SIGTERM of active round), and on-demand single-round execution.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// Authoritative metadata for a built-in research project mini-app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResearchProjectSpec {
    pub app_id: &'static str,
    pub dir_name: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub accent: &'static str,
}

pub const RESEARCH_PROJECTS: &[ResearchProjectSpec] = &[
    ResearchProjectSpec {
        app_id: "duanju",
        dir_name: "duanju",
        title: "短剧研究",
        subtitle: "竖屏短剧题材·人设·套路·分镜军火库",
        accent: "#db2777",
    },
    ResearchProjectSpec {
        app_id: "taishigong",
        dir_name: "taishigong",
        title: "太史公",
        subtitle: "《史记》《汉书》史料考据与剧本弹药库",
        accent: "#b91c1c",
    },
    ResearchProjectSpec {
        app_id: "shenhua",
        dir_name: "baize",
        title: "白泽神话",
        subtitle: "《白泽图》神兽实体·源流·故事圣经库",
        accent: "#4f46e5",
    },
    ResearchProjectSpec {
        app_id: "bencao",
        dir_name: "qujiu",
        title: "本草研究",
        subtitle: "植物·活性成分·提取工艺·方剂药理网络",
        accent: "#059669",
    },
];

/// Resolve either an app ID (`duanju`/`taishigong`/`shenhua`/`bencao`) or the underlying
/// `/home/research/<dir>` name (`baize`/`qujiu`) to its authoritative project spec.
pub fn resolve_project(raw: &str) -> Option<&'static ResearchProjectSpec> {
    let key = raw.trim().to_ascii_lowercase();
    RESEARCH_PROJECTS
        .iter()
        .find(|p| p.app_id == key || p.dir_name == key)
}

/// Check whether `session` is permitted to access `spec` (`write=false` also permits `"home"`).
pub fn is_session_allowed(session: &str, spec: &ResearchProjectSpec, write: bool) -> bool {
    if !write && session == "home" {
        return true;
    }
    session == format!("app-{}", spec.app_id) || session == format!("app-{}", spec.dir_name)
}

fn sqlite_bin() -> &'static str {
    if Path::new("/var/bin/sqlite3").is_file() {
        "/var/bin/sqlite3"
    } else if Path::new("/usr/bin/sqlite3").is_file() {
        "/usr/bin/sqlite3"
    } else {
        "sqlite3"
    }
}

fn aginxresearch_bin() -> &'static str {
    if Path::new("/var/bin/aginxresearch").is_file() {
        "/var/bin/aginxresearch"
    } else {
        "aginxresearch"
    }
}

fn sql_quote(s: &str) -> String {
    format!("'{}'", s.replace('\0', "").replace('\'', "''"))
}

fn sqlite_query_json(db_path: &Path, sql: &str) -> Result<Vec<Value>, String> {
    if !db_path.is_file() {
        return Ok(Vec::new());
    }
    let uri = format!("file:{}?mode=ro", db_path.display());
    let out = Command::new(sqlite_bin())
        .args(["-cmd", ".timeout 2500", "-json", &uri, sql])
        .output()
        .map_err(|e| format!("调用 sqlite3 失败: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("查询数据库失败: {err}"));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str::<Vec<Value>>(trimmed).map_err(|e| format!("解析查询结果失败: {e}"))
}

fn sqlite_exec_write(db_path: &Path, sql: &str) -> Result<(), String> {
    if !db_path.is_file() {
        return Err(format!("研究数据库不存在: {}", db_path.display()));
    }
    let out = Command::new(sqlite_bin())
        .args(["-cmd", ".timeout 3000"])
        .arg(db_path)
        .arg(sql)
        .output()
        .map_err(|e| format!("调用 sqlite3 失败: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("写入研究队列失败: {err}"));
    }
    Ok(())
}

/// Find PIDs of actively running `aginxresearch run .../research/<dir_name>` processes on Linux.
#[cfg(target_os = "linux")]
fn find_active_round_pids(dir_name: &str) -> Vec<i32> {
    let needle = format!("/research/{dir_name}");
    let mut pids = Vec::new();
    let Ok(rd) = fs::read_dir("/proc") else {
        return pids;
    };
    for ent in rd.flatten() {
        let fname = ent.file_name();
        let Some(pid_str) = fname.to_str() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<i32>() else {
            continue;
        };
        let Ok(bytes) = fs::read(ent.path().join("cmdline")) else {
            continue;
        };
        if bytes.is_empty() {
            continue;
        }
        let args: Vec<&str> = bytes
            .split(|&b| b == 0)
            .filter_map(|s| std::str::from_utf8(s).ok())
            .filter(|s| !s.is_empty())
            .collect();
        let is_bin = args
            .first()
            .map(|a| a.ends_with("aginxresearch"))
            .unwrap_or(false);
        let is_run = args.get(1).copied() == Some("run");
        let matches_dir = args.iter().any(|a| {
            let trimmed = a.trim_end_matches('/');
            trimmed.ends_with(&needle)
        });
        if is_bin && is_run && matches_dir {
            pids.push(pid);
        }
    }
    pids
}

#[cfg(not(target_os = "linux"))]
fn find_active_round_pids(_dir_name: &str) -> Vec<i32> {
    Vec::new()
}

fn is_round_active(dir_name: &str) -> bool {
    !find_active_round_pids(dir_name).is_empty()
}

#[cfg(target_os = "linux")]
fn stop_active_round(dir_name: &str) -> usize {
    let pids = find_active_round_pids(dir_name);
    for &pid in &pids {
        // SAFETY: Sending SIGTERM to a verified child/sibling `aginxresearch run` PID.
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }
    }
    pids.len()
}

#[cfg(not(target_os = "linux"))]
fn stop_active_round(_dir_name: &str) -> usize {
    0
}

fn count_table(db_path: &Path, table: &str) -> u64 {
    let sql = format!("SELECT count(*) AS c FROM {table};");
    sqlite_query_json(db_path, &sql)
        .ok()
        .and_then(|rows| rows.first()?.get("c")?.as_u64())
        .unwrap_or(0)
}

fn domain_stats_for(spec: &ResearchProjectSpec, db_path: &Path, done_q: u64, archives: u64, assets: u64) -> Vec<Value> {
    match spec.dir_name {
        "duanju" => vec![
            json!({ "label": "角色人设", "value": count_table(db_path, "prompt_characters") }),
            json!({ "label": "套路梗库", "value": count_table(db_path, "tropes_library") }),
            json!({ "label": "剧情模板", "value": count_table(db_path, "plot_templates") }),
            json!({ "label": "风格提示", "value": count_table(db_path, "prompt_styles") }),
        ],
        "baize" => vec![
            json!({ "label": "神话实体", "value": count_table(db_path, "mythical_entities") }),
            json!({ "label": "实体故事", "value": count_table(db_path, "entity_stories") }),
            json!({ "label": "典籍文献", "value": count_table(db_path, "literature") }),
        ],
        "qujiu" => vec![
            json!({ "label": "本草植物", "value": count_table(db_path, "plants") }),
            json!({ "label": "活性成分", "value": count_table(db_path, "compounds") }),
            json!({ "label": "关联方剂", "value": count_table(db_path, "formulas") }),
        ],
        _ => vec![
            json!({ "label": "史料档案", "value": archives }),
            json!({ "label": "已考题目", "value": done_q }),
            json!({ "label": "采集史证", "value": assets }),
        ],
    }
}

fn instance_dir(home_dir: &Path, spec: &ResearchProjectSpec) -> PathBuf {
    home_dir.join("research").join(spec.dir_name)
}

fn db_file(home_dir: &Path, spec: &ResearchProjectSpec) -> PathBuf {
    instance_dir(home_dir, spec).join(format!("{}.db", spec.dir_name))
}

fn log_file(home_dir: &Path, spec: &ResearchProjectSpec) -> PathBuf {
    home_dir
        .join("research")
        .join("logs")
        .join(format!("{}.log", spec.dir_name))
}

/// Full live status, metrics, archive list (with optional search), queue, log & charter snapshot.
pub fn research_snapshot(home_dir: &Path, project: &str, query: &str) -> Result<Value, String> {
    let spec = resolve_project(project)
        .ok_or_else(|| format!("未知研究项目: {project}"))?;
    let dir = instance_dir(home_dir, spec);
    if !dir.is_dir() {
        return Err(format!("未找到研究目录: {}", dir.display()));
    }
    let db = db_file(home_dir, spec);

    let loop_enabled = dir.join("program.md").is_file();
    let paused = !loop_enabled && dir.join("program.md.off").is_file();
    let active_round = is_round_active(spec.dir_name);

    let db_bytes = fs::metadata(&db).map(|m| m.len()).unwrap_or(0);
    let db_mb = ((db_bytes as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0;

    // Question counts by status
    let mut pending_q: u64 = 0;
    let mut done_q: u64 = 0;
    let mut dead_q: u64 = 0;
    if let Ok(rows) = sqlite_query_json(
        &db,
        "SELECT status, count(*) AS c FROM research_questions GROUP BY status;",
    ) {
        for r in rows {
            let st = r.get("status").and_then(|v| v.as_str()).unwrap_or("");
            let c = r.get("c").and_then(|v| v.as_u64()).unwrap_or(0);
            match st {
                "pending" => pending_q = c,
                "done" => done_q = c,
                "dead" => dead_q = c,
                _ => {}
            }
        }
    }

    // Archive & asset totals
    let mut archives_total: u64 = 0;
    let mut archives_today: u64 = 0;
    let mut last_collected_at = String::new();
    if let Ok(rows) = sqlite_query_json(
        &db,
        "SELECT count(*) AS total, \
         coalesce(sum(CASE WHEN collected_at >= date('now','localtime') THEN 1 ELSE 0 END), 0) AS today, \
         coalesce(max(collected_at), '') AS last_at \
         FROM research_archives;",
    ) && let Some(r) = rows.first()
    {
        archives_total = r.get("total").and_then(|v| v.as_u64()).unwrap_or(0);
        archives_today = r.get("today").and_then(|v| v.as_u64()).unwrap_or(0);
        last_collected_at = r
            .get("last_at")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
    }

    let mut assets_count: u64 = 0;
    let mut assets_mb: f64 = 0.0;
    if let Ok(rows) = sqlite_query_json(
        &db,
        "SELECT count(*) AS c, round(coalesce(sum(bytes),0)/1048576.0, 1) AS mb FROM assets;",
    ) && let Some(r) = rows.first()
    {
        assets_count = r.get("c").and_then(|v| v.as_u64()).unwrap_or(0);
        assets_mb = r.get("mb").and_then(|v| v.as_f64()).unwrap_or(0.0);
    }

    // Recent archives (optionally filtered by search query)
    let q_trim = query.trim();
    let archives_sql = if q_trim.is_empty() {
        "SELECT id, coalesce(question_id,'') AS question_id, coalesce(title,'') AS title, \
         substr(coalesce(summary, content, ''), 1, 200) AS preview, \
         coalesce(collected_at,'') AS collected_at \
         FROM research_archives ORDER BY id DESC LIMIT 25;"
            .to_string()
    } else {
        let pat = sql_quote(&format!("%{q_trim}%"));
        format!(
            "SELECT id, coalesce(question_id,'') AS question_id, coalesce(title,'') AS title, \
             substr(coalesce(summary, content, ''), 1, 200) AS preview, \
             coalesce(collected_at,'') AS collected_at \
             FROM research_archives \
             WHERE title LIKE {pat} OR summary LIKE {pat} \
             ORDER BY id DESC LIMIT 25;"
        )
    };
    let recent_archives = sqlite_query_json(&db, &archives_sql).unwrap_or_default();

    // Pending & recently completed questions
    let queue_pending = sqlite_query_json(
        &db,
        "SELECT id, coalesce(question_id,'') AS question_id, coalesce(question_text,'') AS text, \
         coalesce(priority,0) AS priority, coalesce(created_at,'') AS created_at \
         FROM research_questions WHERE status='pending' \
         ORDER BY priority DESC, id ASC LIMIT 30;",
    )
    .unwrap_or_default();

    let queue_recent_done = sqlite_query_json(
        &db,
        "SELECT id, coalesce(question_id,'') AS question_id, coalesce(question_text,'') AS text, \
         coalesce(updated_at, created_at, '') AS updated_at \
         FROM research_questions WHERE status='done' \
         ORDER BY id DESC LIMIT 12;",
    )
    .unwrap_or_default();

    let domain_stats = domain_stats_for(spec, &db, done_q, archives_total, assets_count);

    // Recent log tail (bounded to last 30 lines)
    let log_raw = fs::read_to_string(log_file(home_dir, spec)).unwrap_or_default();
    let tail: Vec<&str> = log_raw
        .lines()
        .rev()
        .take(30)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();

    // Program charter excerpt
    let prog_path = if loop_enabled {
        dir.join("program.md")
    } else {
        dir.join("program.md.off")
    };
    let program_excerpt: String = fs::read_to_string(prog_path)
        .unwrap_or_default()
        .chars()
        .take(2400)
        .collect();

    Ok(json!({
        "id": spec.app_id,
        "dir": spec.dir_name,
        "title": spec.title,
        "subtitle": spec.subtitle,
        "accent": spec.accent,
        "running": loop_enabled,
        "paused": paused,
        "active_round": active_round,
        "db_mb": db_mb,
        "assets_count": assets_count,
        "assets_mb": assets_mb,
        "archives_total": archives_total,
        "archives_today": archives_today,
        "last_collected_at": last_collected_at,
        "questions": {
            "pending": pending_q,
            "done": done_q,
            "dead": dead_q,
            "total": pending_q + done_q + dead_q,
        },
        "domain_stats": domain_stats,
        "recent_archives": recent_archives,
        "queue_pending": queue_pending,
        "queue_recent_done": queue_recent_done,
        "recent_log": tail.join("\n"),
        "program_excerpt": program_excerpt,
        "query": q_trim,
    }))
}

/// Fetch complete full-text archive entry by numeric row ID for the Reader View.
pub fn research_archive_detail(home_dir: &Path, project: &str, id: i64) -> Result<Value, String> {
    if id <= 0 {
        return Err("无效的档案编号".into());
    }
    let spec = resolve_project(project)
        .ok_or_else(|| format!("未知研究项目: {project}"))?;
    let db = db_file(home_dir, spec);
    let sql = format!(
        "SELECT id, coalesce(question_id,'') AS question_id, \
         coalesce(archive_type,'') AS archive_type, \
         coalesce(title,'') AS title, \
         coalesce(content, summary, '') AS content, \
         coalesce(summary,'') AS summary, \
         coalesce(source_url,'') AS source_url, \
         coalesce(collected_at,'') AS collected_at \
         FROM research_archives WHERE id = {id} LIMIT 1;"
    );
    let rows = sqlite_query_json(&db, &sql)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| format!("未找到编号为 {id} 的研究档案"))
}

/// Toggle continuous research loop for one project (`program.md` <-> `program.md.off`).
/// Pausing also sends SIGTERM to any active `aginxresearch run` for this specific project.
pub fn research_toggle(home_dir: &Path, project: &str, enabled: bool) -> Result<Value, String> {
    let spec = resolve_project(project)
        .ok_or_else(|| format!("未知研究项目: {project}"))?;
    let dir = instance_dir(home_dir, spec);
    if !dir.is_dir() {
        return Err(format!("未找到研究目录: {}", spec.dir_name));
    }
    let on_p = dir.join("program.md");
    let off_p = dir.join("program.md.off");
    let mut stopped_pids = 0usize;
    if enabled {
        if !on_p.is_file() {
            if off_p.is_file() {
                fs::rename(&off_p, &on_p).map_err(|e| format!("开启研究失败: {e}"))?;
            } else {
                return Err("缺少研究纲领文件 program.md.off，无法启动".into());
            }
        }
    } else {
        if on_p.is_file() {
            fs::rename(&on_p, &off_p).map_err(|e| format!("暂停研究失败: {e}"))?;
        }
        stopped_pids = stop_active_round(spec.dir_name);
    }
    Ok(json!({
        "ok": true,
        "id": spec.app_id,
        "dir": spec.dir_name,
        "running": on_p.is_file(),
        "stopped_rounds": stopped_pids,
    }))
}

/// Add a new high-priority `pending` question directly into the project's `research_questions` table.
pub fn research_add_question(
    home_dir: &Path,
    project: &str,
    question: &str,
) -> Result<Value, String> {
    let spec = resolve_project(project)
        .ok_or_else(|| format!("未知研究项目: {project}"))?;
    let q = question.trim();
    if q.is_empty() {
        return Err("请输入研究问题或课题方向".into());
    }
    if q.chars().count() > 400 {
        return Err("单个研究问题请控制在 400 字以内".into());
    }
    let db = db_file(home_dir, spec);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let qid = format!("phone-{ts}");
    let sql = format!(
        "INSERT INTO research_questions \
         (question_id, question_text, status, priority, depth, fails, created_at, updated_at) \
         VALUES ({}, {}, 'pending', 10, 0, 0, datetime('now','localtime'), datetime('now','localtime'));",
        sql_quote(&qid),
        sql_quote(q),
    );
    sqlite_exec_write(&db, &sql)?;
    Ok(json!({
        "ok": true,
        "id": spec.app_id,
        "question_id": qid,
        "text": q,
    }))
}

/// Trigger one single on-demand round (`aginxresearch run <dir> --rounds 1`) without turning on
/// the infinite background loop. Refuses if queue is empty or a round is already executing.
pub fn research_run_once(home_dir: &Path, project: &str) -> Result<Value, String> {
    let spec = resolve_project(project)
        .ok_or_else(|| format!("未知研究项目: {project}"))?;
    let dir = instance_dir(home_dir, spec);
    if !dir.is_dir() {
        return Err(format!("未找到研究目录: {}", spec.dir_name));
    }
    if is_round_active(spec.dir_name) {
        return Err("当前项目已有一轮研究正在执行，请稍候刷新进展".into());
    }
    let db = db_file(home_dir, spec);
    let pending = sqlite_query_json(
        &db,
        "SELECT count(*) AS c FROM research_questions WHERE status='pending';",
    )
    .ok()
    .and_then(|rows| rows.first()?.get("c")?.as_u64())
    .unwrap_or(0);
    if pending == 0 {
        return Err("待研究队列为空（0 条），请先在「研究队列」输入新课题或点快捷选题".into());
    }

    let log_p = log_file(home_dir, spec);
    if let Some(parent) = log_p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let dir_clone = dir.clone();
    let dir_name = spec.dir_name.to_string();
    std::thread::spawn(move || {
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_p) {
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let _ = writeln!(f, "=== manual-run ts={ts} {dir_name} (rounds=1) ===");
            let out_f = f.try_clone().ok();
            let err_f = f.try_clone().ok();
            let mut cmd = Command::new(aginxresearch_bin());
            cmd.args(["run"])
                .arg(&dir_clone)
                .args(["--rounds", "1"])
                .env("HOME", "/root")
                .env("TZ", "CST-8")
                .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin");
            if let Some(of) = out_f {
                cmd.stdout(Stdio::from(of));
            }
            if let Some(ef) = err_f {
                cmd.stderr(Stdio::from(ef));
            }
            let rc = cmd
                .status()
                .ok()
                .and_then(|s| s.code())
                .unwrap_or(-1);
            let _ = writeln!(f, "--- rc={rc}");
        }
    });

    Ok(json!({
        "ok": true,
        "id": spec.app_id,
        "dir": spec.dir_name,
        "started": true,
        "pending": pending,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_mock_research_db(db_path: &Path) {
        let schema = "\
            CREATE TABLE research_questions (\
                id INTEGER PRIMARY KEY, question_id TEXT, question_text TEXT, status TEXT, \
                priority INTEGER, created_at TEXT, updated_at TEXT, depth INTEGER, parent_id INTEGER, fails INTEGER\
            );\
            CREATE TABLE research_archives (\
                id INTEGER PRIMARY KEY, question_id TEXT, archive_type TEXT, title TEXT, \
                content TEXT, summary TEXT, source_url TEXT, collected_at TEXT\
            );\
            CREATE TABLE assets (\
                id INTEGER PRIMARY KEY, question_id TEXT, url TEXT, path TEXT, kind TEXT, \
                bytes INTEGER, sha TEXT, collected_at TEXT\
            );\
            INSERT INTO research_questions (question_id, question_text, status, priority, depth, fails, created_at, updated_at) \
            VALUES ('q-1', '司马迁《报任安书》纪年考', 'done', 5, 0, 0, '2026-10-25 12:00:00', '2026-10-25 13:00:00');\
            INSERT INTO research_archives (question_id, archive_type, title, content, summary, source_url, collected_at) \
            VALUES ('q-1', 'note', '报任安书考据', '完整正文内容：征和二年七月。', '核心摘要：征和二年七月。', 'https://example.org/shiji', '2026-10-25 13:00:00');\
            INSERT INTO assets (question_id, url, path, kind, bytes, sha, collected_at) \
            VALUES ('q-1', 'https://example.org/a.jpg', 'assets/a.jpg', 'image', 2097152, 'abc', '2026-10-25 13:00:00');";
        let out = Command::new(sqlite_bin())
            .arg(db_path)
            .arg(schema)
            .output()
            .expect("sqlite3 available for unit tests");
        assert!(out.status.success(), "init db stderr={}", String::from_utf8_lossy(&out.stderr));
    }

    #[test]
    fn project_resolution_and_session_acl_enforce_isolation() {
        let sh = resolve_project("shenhua").expect("shenhua resolves");
        assert_eq!(sh.dir_name, "baize");
        assert!(is_session_allowed("app-shenhua", sh, true));
        assert!(is_session_allowed("home", sh, false));
        assert!(!is_session_allowed("home", sh, true));
        assert!(!is_session_allowed("app-duanju", sh, false));
        assert!(resolve_project("../etc/passwd").is_none());
        assert!(resolve_project("unknown").is_none());
    }

    #[test]
    fn snapshot_toggle_queue_and_reader_work_end_to_end() {
        let dir = std::env::temp_dir().join(format!("baize-research-host-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let tdir = dir.join("research/taishigong");
        fs::create_dir_all(&tdir).unwrap();
        fs::create_dir_all(dir.join("research/logs")).unwrap();
        fs::write(tdir.join("program.md.off"), "# 太史公研究纲领\n只收可拍史料。").unwrap();
        fs::write(dir.join("research/logs/taishigong.log"), "=== 2026-10-25 ===\n[1] 完成\n--- rc=0\n").unwrap();
        create_mock_research_db(&tdir.join("taishigong.db"));

        // Initially paused, pending=0, done=1, archives=1
        let snap = research_snapshot(&dir, "taishigong", "").unwrap();
        assert_eq!(snap["running"], json!(false));
        assert_eq!(snap["paused"], json!(true));
        assert_eq!(snap["archives_total"], json!(1));
        assert_eq!(snap["questions"]["done"], json!(1));
        assert_eq!(snap["questions"]["pending"], json!(0));
        assert_eq!(snap["assets_count"], json!(1));
        assert_eq!(snap["recent_archives"].as_array().unwrap().len(), 1);

        // Negative: run_once must refuse when pending == 0
        assert!(research_run_once(&dir, "taishigong").is_err());

        // Negative: empty or overly long question rejected
        assert!(research_add_question(&dir, "taishigong", "   ").is_err());
        assert!(research_add_question(&dir, "taishigong", &"字".repeat(401)).is_err());

        // Positive: add question with single quotes (SQL escape test)
        let added = research_add_question(&dir, "taishigong", "核对「刀环」与 '汉书' 礼制细节").unwrap();
        assert_eq!(added["ok"], json!(true));

        let snap2 = research_snapshot(&dir, "taishigong", "报任安书").unwrap();
        assert_eq!(snap2["questions"]["pending"], json!(1));
        assert_eq!(snap2["queue_pending"].as_array().unwrap().len(), 1);
        assert!(snap2["queue_pending"][0]["text"].as_str().unwrap().contains("刀环"));
        assert_eq!(snap2["recent_archives"].as_array().unwrap().len(), 1);

        // Search miss returns 0 archives cleanly
        let snap_miss = research_snapshot(&dir, "taishigong", "完全不存在的关键词xyz").unwrap();
        assert_eq!(snap_miss["recent_archives"].as_array().unwrap().len(), 0);

        // Reader detail positive + negative
        let det = research_archive_detail(&dir, "taishigong", 1).unwrap();
        assert!(det["content"].as_str().unwrap().contains("征和二年七月"));
        assert!(research_archive_detail(&dir, "taishigong", 9999).is_err());
        assert!(research_archive_detail(&dir, "taishigong", 0).is_err());

        // Toggle ON -> program.md exists; toggle OFF -> program.md.off restored
        let t_on = research_toggle(&dir, "taishigong", true).unwrap();
        assert_eq!(t_on["running"], json!(true));
        assert!(tdir.join("program.md").is_file());
        assert!(!tdir.join("program.md.off").is_file());

        let t_off = research_toggle(&dir, "taishigong", false).unwrap();
        assert_eq!(t_off["running"], json!(false));
        assert!(!tdir.join("program.md").is_file());
        assert!(tdir.join("program.md.off").is_file());

        let _ = fs::remove_dir_all(&dir);
    }
}
