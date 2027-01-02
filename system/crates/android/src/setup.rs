//! Pure-Rust runtime provisioning (`setup-runtime`), sparse ext4 userdata inflation, and
//! clean uninstallation (`uninstall`) for `aginx-android` (太虚).
//!
//! Zero external `curl`, `zstd`, or `mkfs.ext4` dependencies: streams the 415 MB runtime
//! directly from domestic DupHub (or GitHub Release fallback) to disk, verifies SHA-256,
//! decompresses via pure-Rust `ruzstd` + `tar`, and writes atomic progress JSON for the
//! 「太虚」 UI.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::images::{validate_ext4_image, ContainerConfig};
use crate::netlink;
use crate::runtime;

pub const DEFAULT_DUPHUB_RUNTIME_MANIFEST: &str =
    "https://duphub.com/releases/baize/android-runtime/latest.json";
pub const DEFAULT_GITHUB_RUNTIME_API: &str =
    "https://api.github.com/repos/yinnho/baize/releases/tags/android-runtime-v1.0.0";
pub const KEEP_ALIVE_FLAG_PATH: &str = "/home/android/keep_alive";
pub const SETUP_PROGRESS_PATH: &str = "/run/baize-android/setup-progress.json";

/// Embedded 16 GiB sparse ext4 volume template (`mke2fs -t ext4 -O ^orphan_file,^metadata_csum_seed,^64bit`).
pub const EMPTY_USERDATA_EXT4_SPARSE_GZ: &[u8] =
    include_bytes!("../assets/empty-userdata-ext4.sparse.gz");

const SPARSE_MAGIC: &[u8; 8] = b"BZSP\x01\x00\x00\x00";

/// Inflate our gzipped `BZSP` sparse ext4 template directly into `dst` (allocating only ~4 MB of
/// actual ext4 metadata blocks inside a 16 GiB sparse file). Zero `mkfs.ext4` dependency!
pub fn inflate_sparse_ext4_template(gz_bytes: &[u8], dst: &Path) -> Result<()> {
    let mut dec = GzDecoder::new(gz_bytes);
    let mut hdr = [0u8; 16];
    dec.read_exact(&mut hdr)
        .context("read sparse ext4 template header")?;
    if &hdr[..8] != SPARSE_MAGIC {
        bail!("corrupt sparse ext4 template magic");
    }
    let total_size = u64::from_le_bytes(hdr[8..16].try_into().unwrap());
    if total_size < 64 * 1024 * 1024 || total_size > 64u64 * 1024 * 1024 * 1024 {
        bail!("invalid sparse ext4 template total_size={total_size}");
    }

    if let Some(p) = dst.parent() {
        fs::create_dir_all(p)?;
    }
    let mut out = File::create(dst)
        .with_context(|| format!("create sparse ext4 file {}", dst.display()))?;
    out.set_len(total_size)?;

    let mut chdr = [0u8; 12];
    let mut buf = Vec::new();
    let mut chunks = 0usize;
    loop {
        match dec.read_exact(&mut chdr) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e).context("read sparse ext4 chunk header"),
        }
        let offset = u64::from_le_bytes(chdr[0..8].try_into().unwrap());
        let len = u32::from_le_bytes(chdr[8..12].try_into().unwrap()) as usize;
        if len == 0 {
            break;
        }
        if offset.saturating_add(len as u64) > total_size || len > 32 * 1024 * 1024 {
            bail!("invalid sparse ext4 chunk offset={offset} len={len}");
        }
        buf.resize(len, 0);
        dec.read_exact(&mut buf)
            .with_context(|| format!("read sparse ext4 chunk data at {offset}"))?;
        out.seek(SeekFrom::Start(offset))?;
        out.write_all(&buf)?;
        chunks += 1;
    }
    if chunks == 0 {
        bail!("sparse ext4 template contained zero data chunks");
    }
    out.flush()?;
    drop(out);
    validate_ext4_image(dst)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupProgress {
    pub phase: String,
    pub percent: u8,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub version: String,
    pub source: String,
    pub message: String,
    pub error: Option<String>,
    pub updated_at: u64,
}

#[derive(Debug, Clone)]
pub struct SetupRuntimeOpts {
    pub custom_url: Option<String>,
    pub custom_sha256: Option<String>,
    pub no_start: bool,
    pub keep_alive: bool,
    pub progress_path: PathBuf,
}

impl Default for SetupRuntimeOpts {
    fn default() -> Self {
        Self {
            custom_url: None,
            custom_sha256: None,
            no_start: false,
            keep_alive: true,
            progress_path: PathBuf::from(SETUP_PROGRESS_PATH),
        }
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn write_progress(path: &Path, p: &SetupProgress) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(raw) = serde_json::to_vec(p) {
        if fs::write(&tmp, raw).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}

fn parse_sha256_token(raw: &str) -> Result<String> {
    let tok = raw
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if tok.len() != 64 || !tok.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("invalid SHA-256 digest: {:?}", raw.trim());
    }
    Ok(tok)
}

fn is_direct_domestic_url(url: &str) -> bool {
    url.starts_with("https://duphub.com/")
        || url.starts_with("http://duphub.com/")
        || url.starts_with("http://127.0.0.1")
        || url.starts_with("http://localhost")
}

fn build_client(url: &str, timeout_secs: u64) -> Result<reqwest::blocking::Client> {
    let mut b = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(12));
    if is_direct_domestic_url(url) {
        b = b.no_proxy();
    }
    b.build().context("build HTTP client")
}

fn resolve_runtime_asset() -> Result<(String, String, String, String, u64)> {
    // 1. Try domestic DupHub mirror first (direct no_proxy)
    let try_manifest = |manifest_url: &str, src_label: &str| -> Result<(String, String, String, String, u64)> {
        let client = build_client(manifest_url, 15)?;
        let resp = client
            .get(manifest_url)
            .header("User-Agent", "baize-taixu/1.0")
            .header("Accept", "application/json")
            .send()
            .with_context(|| format!("GET {manifest_url}"))?;
        if !resp.status().is_success() {
            bail!("{manifest_url} returned HTTP {}", resp.status().as_u16());
        }
        let doc: Value = resp.json().context("parse runtime release manifest")?;
        let tag = doc
            .get("tag_name")
            .and_then(|v| v.as_str())
            .unwrap_or("android-runtime-v1.0.0")
            .to_string();
        let assets = doc
            .get("assets")
            .and_then(|v| v.as_array())
            .ok_or_else(|| anyhow!("manifest missing assets array"))?;
        let mut zst_url = String::new();
        let mut zst_size = 0u64;
        let mut sha_url = String::new();
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if name.ends_with("-arm64.tar.zst") {
                zst_url = url.to_string();
                zst_size = a.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            } else if name.ends_with("-arm64.tar.zst.sha256") {
                sha_url = url.to_string();
            }
        }
        if zst_url.is_empty() || sha_url.is_empty() {
            bail!("manifest {manifest_url} missing .tar.zst or .sha256 asset");
        }
        let sha_raw = client
            .get(&sha_url)
            .header("User-Agent", "baize-taixu/1.0")
            .send()
            .with_context(|| format!("GET {sha_url}"))?
            .error_for_status()?
            .text()?;
        let sha = parse_sha256_token(&sha_raw)?;
        Ok((src_label.to_string(), tag, zst_url, sha, zst_size))
    };

    match try_manifest(DEFAULT_DUPHUB_RUNTIME_MANIFEST, "duphub") {
        Ok(found) => Ok(found),
        Err(dup_err) => try_manifest(DEFAULT_GITHUB_RUNTIME_API, "github").map_err(|gh_err| {
            anyhow!("无法获取太虚运行时镜像清单（DupHub: {dup_err:#}；GitHub: {gh_err:#}）")
        }),
    }
}

/// Stream-decompress `baize-android-runtime-*.tar.zst` into `img_dir/{system.img, vendor.img}`
/// using pure-Rust `ruzstd` + `tar` (zero `zstd` binary, constant small RAM footprint).
pub fn extract_runtime_tar_zst(archive_path: &Path, img_dir: &Path) -> Result<(u64, u64)> {
    fs::create_dir_all(img_dir)?;
    let f = File::open(archive_path)
        .with_context(|| format!("open runtime archive {}", archive_path.display()))?;
    let dec = ruzstd::StreamingDecoder::new(std::io::BufReader::with_capacity(256 * 1024, f))
        .map_err(|e| anyhow!("init zstd decoder: {e}"))?;
    let mut ar = tar::Archive::new(dec);

    let sys_tmp = img_dir.join("system.img.tmp");
    let ven_tmp = img_dir.join("vendor.img.tmp");
    let _ = fs::remove_file(&sys_tmp);
    let _ = fs::remove_file(&ven_tmp);

    let mut sys_len = 0u64;
    let mut ven_len = 0u64;

    for entry in ar.entries().context("read runtime tar entries")? {
        let mut e = entry.context("parse runtime tar entry")?;
        let p = e.path().context("entry path")?;
        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if fname == "system.img" {
            let mut out = File::create(&sys_tmp)?;
            sys_len = std::io::copy(&mut e, &mut out)?;
            out.flush()?;
        } else if fname == "vendor.img" {
            let mut out = File::create(&ven_tmp)?;
            ven_len = std::io::copy(&mut e, &mut out)?;
            out.flush()?;
        }
    }

    if sys_len == 0 || ven_len == 0 {
        let _ = fs::remove_file(&sys_tmp);
        let _ = fs::remove_file(&ven_tmp);
        bail!("runtime archive missing system.img ({sys_len}B) or vendor.img ({ven_len}B)");
    }

    validate_ext4_image(&sys_tmp).context("validate extracted system.img")?;
    validate_ext4_image(&ven_tmp).context("validate extracted vendor.img")?;

    fs::rename(&sys_tmp, img_dir.join("system.img"))?;
    fs::rename(&ven_tmp, img_dir.join("vendor.img"))?;
    Ok((sys_len, ven_len))
}

pub fn setup_runtime(cfg: &ContainerConfig, opts: &SetupRuntimeOpts) -> Result<Value> {
    let mut prog = SetupProgress {
        phase: "probing".into(),
        percent: 2,
        bytes_done: 0,
        bytes_total: 0,
        version: String::new(),
        source: String::new(),
        message: "正在查询太虚极简安卓运行镜像…".into(),
        error: None,
        updated_at: unix_now(),
    };
    write_progress(&opts.progress_path, &prog);

    let fail = |prog: &mut SetupProgress, err: anyhow::Error| -> anyhow::Error {
        prog.phase = "error".into();
        prog.error = Some(format!("{err:#}"));
        prog.message = format!("安装失败：{err:#}");
        prog.updated_at = unix_now();
        write_progress(&opts.progress_path, prog);
        err
    };

    let (source, version, url, expected_sha, expected_size) = match (&opts.custom_url, &opts.custom_sha256) {
        (Some(u), Some(s)) => {
            let allow_http = std::env::var("BAIZE_ALLOW_INSECURE_HTTP").ok().as_deref() == Some("1");
            if !u.trim().starts_with("https://") && !(allow_http && u.trim().starts_with("http://")) {
                return Err(fail(
                    &mut prog,
                    anyhow!("--url must use https:// (plaintext http:// is blocked)"),
                ));
            }
            let sha = match parse_sha256_token(s) {
                Ok(v) => v,
                Err(e) => return Err(fail(&mut prog, e)),
            };
            ("custom".to_string(), "custom".to_string(), u.trim().to_string(), sha, 0)
        }
        (Some(_), None) => {
            return Err(fail(&mut prog, anyhow!("--url requires --sha256 (fail-closed)")));
        }
        _ => match resolve_runtime_asset() {
            Ok(v) => v,
            Err(e) => return Err(fail(&mut prog, e)),
        },
    };

    prog.source = source.clone();
    prog.version = version.clone();
    prog.bytes_total = expected_size;
    prog.phase = "downloading".into();
    prog.percent = 5;
    prog.message = format!(
        "正在从{}下载太虚镜像 {}…",
        if source == "duphub" { "国内 DupHub" } else { &source },
        version
    );
    prog.updated_at = unix_now();
    write_progress(&opts.progress_path, &prog);

    let staging_dir = cfg.state_dir.join("staging");
    fs::create_dir_all(&staging_dir)?;
    let archive_path = staging_dir.join("runtime.tar.zst.part");
    let _ = fs::remove_file(&archive_path);

    let dl_res: Result<String> = (|| {
        let client = build_client(&url, 900)?;
        let mut resp = client
            .get(&url)
            .header("User-Agent", "baize-taixu/1.0")
            .send()
            .with_context(|| format!("download {url}"))?;
        if !resp.status().is_success() {
            bail!("HTTP {} downloading {url}", resp.status().as_u16());
        }
        if let Some(cl) = resp.content_length() {
            prog.bytes_total = cl;
        }
        let mut out = File::create(&archive_path)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut done = 0u64;
        let mut last_flush = Instant::now();
        loop {
            let n = resp.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            done += n as u64;
            if last_flush.elapsed() >= Duration::from_millis(350) {
                prog.bytes_done = done;
                let pct = if prog.bytes_total > 0 {
                    5 + ((done.saturating_mul(65)) / prog.bytes_total).min(65) as u8
                } else {
                    35
                };
                prog.percent = pct;
                prog.message = format!(
                    "下载中 {:.1} / {:.1} MB…",
                    done as f64 / (1024.0 * 1024.0),
                    prog.bytes_total as f64 / (1024.0 * 1024.0)
                );
                prog.updated_at = unix_now();
                write_progress(&opts.progress_path, &prog);
                last_flush = Instant::now();
            }
        }
        out.flush()?;
        prog.bytes_done = done;
        Ok(hex::encode(hasher.finalize()))
    })();

    let got_sha = match dl_res {
        Ok(s) => s,
        Err(e) => {
            let _ = fs::remove_file(&archive_path);
            return Err(fail(&mut prog, e));
        }
    };

    prog.phase = "verifying".into();
    prog.percent = 72;
    prog.message = "正在校验 SHA-256 完整性…".into();
    prog.updated_at = unix_now();
    write_progress(&opts.progress_path, &prog);

    if got_sha != expected_sha {
        let _ = fs::remove_file(&archive_path);
        return Err(fail(
            &mut prog,
            anyhow!("SHA-256 校验失败：期望 {expected_sha}，实测 {got_sha}"),
        ));
    }

    // Stop any running instance cleanly before replacing read-only images
    let _ = runtime::stop(cfg);

    prog.phase = "extracting".into();
    prog.percent = 76;
    prog.message = "正在解压纯 64 位极简镜像（system.img + vendor.img）…".into();
    prog.updated_at = unix_now();
    write_progress(&opts.progress_path, &prog);

    let img_dir = cfg.state_dir.join("images");
    let (sys_len, ven_len) = match extract_runtime_tar_zst(&archive_path, &img_dir) {
        Ok(v) => v,
        Err(e) => {
            let _ = fs::remove_file(&archive_path);
            return Err(fail(&mut prog, e));
        }
    };
    let _ = fs::remove_file(&archive_path);
    let _ = fs::remove_dir_all(&staging_dir);

    let _ = fs::write(
        cfg.state_dir.join("runtime-version.txt"),
        format!("{version}\n"),
    );

    if opts.keep_alive {
        if let Some(p) = Path::new(KEEP_ALIVE_FLAG_PATH).parent() {
            let _ = fs::create_dir_all(p);
        }
        let _ = fs::write(KEEP_ALIVE_FLAG_PATH, b"1\n");
    }

    let mut started = false;
    let mut capsule_ok = false;

    if !opts.no_start {
        prog.phase = "starting".into();
        prog.percent = 88;
        prog.message = "正在启动太虚极简安卓运行空间…".into();
        prog.updated_at = unix_now();
        write_progress(&opts.progress_path, &prog);

        if let Err(e) = runtime::start(cfg) {
            return Err(fail(&mut prog, e));
        }
        started = true;

        // Wait up to 60s for Android `sys.boot_completed=1`
        for _ in 0..60 {
            if let Ok((0, out)) = runtime::exec_capture_in_container(
                cfg,
                &["/system/bin/getprop".into(), "sys.boot_completed".into()],
            ) {
                if out.trim() == "1" {
                    break;
                }
            }
            std::thread::sleep(Duration::from_secs(1));
        }

        prog.phase = "activating_capsule".into();
        prog.percent = 95;
        prog.message = "正在激活 BaizeCapsule v2.0（桌面/通知/输入法）…".into();
        prog.updated_at = unix_now();
        write_progress(&opts.progress_path, &prog);

        if let Ok(rep) = runtime::setup_capsule(cfg) {
            capsule_ok = rep.ok;
        }
    }

    prog.phase = "done".into();
    prog.percent = 100;
    prog.message = "太虚已就绪".into();
    prog.updated_at = unix_now();
    write_progress(&opts.progress_path, &prog);

    Ok(json!({
        "ok": true,
        "version": version,
        "source": source,
        "system_bytes": sys_len,
        "vendor_bytes": ven_len,
        "started": started,
        "capsule_ok": capsule_ok,
        "keep_alive": opts.keep_alive,
    }))
}

/// Remove synced Android shortcut apps under `/home/ui/apps/*` (identified strictly by having
/// `"android_package"` inside `app.json` — never touches native Baize or third-party web apps).
pub fn remove_synced_android_shortcuts(apps_dir: &Path) -> Vec<String> {
    let mut removed = Vec::new();
    let Ok(rd) = fs::read_dir(apps_dir) else {
        return removed;
    };
    for ent in rd.flatten() {
        let dir = ent.path();
        if !dir.is_dir() {
            continue;
        }
        let manifest = dir.join("app.json");
        let Ok(raw) = fs::read_to_string(&manifest) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        if val
            .get("android_package")
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.is_empty())
        {
            if fs::remove_dir_all(&dir).is_ok() {
                if let Some(name) = dir.file_name().and_then(|s| s.to_str()) {
                    removed.push(name.to_string());
                }
            }
        }
    }
    removed
}

pub fn uninstall_runtime(cfg: &ContainerConfig, purge_data: bool) -> Result<Value> {
    let _ = runtime::stop(cfg);
    netlink::teardown_nftables_nat();

    let _ = fs::remove_file(KEEP_ALIVE_FLAG_PATH);
    let _ = fs::remove_file(crate::apps::apps_registry_path(cfg));
    if cfg.state_dir.exists() {
        let _ = fs::remove_dir_all(&cfg.state_dir);
    }
    if cfg.run_dir.exists() {
        let _ = fs::remove_dir_all(&cfg.run_dir);
    }

    let home_dir = cfg
        .data_dir
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or_else(|| Path::new("/home"));
    let removed_shortcuts = remove_synced_android_shortcuts(&home_dir.join("ui/apps"));

    let mut data_purged = false;
    if purge_data {
        let ud = runtime::userdata_img_path(cfg);
        let _ = fs::remove_file(&ud);
        if cfg.data_dir.exists() {
            let _ = fs::remove_dir_all(&cfg.data_dir);
        }
        data_purged = true;
    }

    Ok(json!({
        "ok": true,
        "runtime_removed": true,
        "data_purged": data_purged,
        "removed_shortcuts": removed_shortcuts,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inflate_embedded_sparse_ext4_template_produces_valid_16gib_ext4_and_rejects_corrupt() {
        let td = std::env::temp_dir().join(format!("baize-ext4-tpl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&td);
        fs::create_dir_all(&td).unwrap();

        // Positive: embedded 27 KB template inflates into valid 16 GiB sparse ext4 volume
        let img = td.join("userdata.img");
        inflate_sparse_ext4_template(EMPTY_USERDATA_EXT4_SPARSE_GZ, &img).unwrap();
        let meta = fs::metadata(&img).unwrap();
        assert_eq!(meta.len(), 16u64 * 1024 * 1024 * 1024);
        validate_ext4_image(&img).unwrap();

        // Negative: bad gzip / wrong magic must fail cleanly
        let bad = td.join("bad.img");
        assert!(inflate_sparse_ext4_template(b"not-gzip", &bad).is_err());

        let _ = fs::remove_dir_all(&td);
    }

    #[test]
    fn remove_synced_android_shortcuts_only_deletes_android_package_apps() {
        let td = std::env::temp_dir().join(format!("baize-rm-apps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&td);
        fs::create_dir_all(td.join("wx")).unwrap();
        fs::write(
            td.join("wx/app.json"),
            r#"{"id":"wx","name":"微信","android_package":"com.tencent.mm"}"#,
        )
        .unwrap();
        fs::create_dir_all(td.join("jianmu")).unwrap();
        fs::write(td.join("jianmu/app.json"), r#"{"id":"jianmu","name":"建木"}"#).unwrap();

        let removed = remove_synced_android_shortcuts(&td);
        assert_eq!(removed, vec!["wx".to_string()]);
        assert!(!td.join("wx").exists());
        assert!(td.join("jianmu").exists());

        let _ = fs::remove_dir_all(&td);
    }
}
