//! Pure-Rust HTTP Range Streaming Reader & Shared Chunk Cache (`media_http.rs`).
//!
//! Enables zero-download-wait online playback and instant random-access Seek for MP4/MOV/MKV
//! streams directly inside `VideoDemuxer` and `symphonia` (`AudioPlayer`), sharing a single
//! 512 KiB chunk LRU cache + single-flight downloader + background prefetcher between the
//! video decode thread and the audio decode thread (zero 2x bandwidth duplication!).

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{self, Read, Seek, SeekFrom};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use symphonia::core::io::MediaSource;

use crate::settings_host::{build_http_client_for, env_pick, parse_env_file, ENV_FILE_PATH};

pub const DEFAULT_MEDIA_UA: &str = "Mozilla/5.0 (Linux; Android 13; Mobile) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Mobile Safari/537.36";

const CHUNK_SIZE: usize = 1024 * 1024; // 1 MiB per HTTP Range chunk (halves RTTs for 1080p/4K streams)
const MAX_CACHED_CHUNKS: usize = 20; // ~20 MiB bounded RAM cache
const INITIAL_PROBE_LEN: usize = CHUNK_SIZE; // Pre-warm full chunk 0 on open (zero wasted fetch!)
const PREFETCH_AHEAD: u64 = 3; // Prefetch next 3 MiB sequentially in background

static PROXY_PROBE_CACHE: OnceLock<Mutex<Option<(String, bool, Instant)>>> = OnceLock::new();
static HOST_PROXY_PREF: OnceLock<Mutex<HashMap<String, (bool, Instant)>>> = OnceLock::new();

fn extract_host_lower(url: &str) -> String {
    let s = url
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let authority = s.split('/').next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    host.to_ascii_lowercase()
}

/// Extract `host:port` from a proxy URL (`socks5h://192.168.1.5:7891`, `http://user:pass@127.0.0.1:7890`, etc.).
pub(crate) fn extract_proxy_host_port(proxy_url: &str) -> Option<(String, u16)> {
    let raw = proxy_url.trim();
    let (scheme, rest) = raw.split_once("://")?;
    let authority = rest.split('/').next().unwrap_or("").trim();
    let host_port = authority.rsplit('@').next().unwrap_or(authority).trim();
    if host_port.is_empty() {
        return None;
    }
    let default_port: u16 = match scheme.to_ascii_lowercase().as_str() {
        "socks5" | "socks5h" | "socks4" | "socks4a" => 1080, // D14-exempt: IANA SOCKS5 default port
        "https" => 443,
        _ => 8080,
    };
    if let Some(after_l) = host_port.strip_prefix('[') {
        let (h, after_r) = after_l.split_once(']')?;
        if h.is_empty() {
            return None;
        }
        let port = after_r
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(default_port);
        return Some((h.to_string(), port));
    }
    if let Some((h, p_str)) = host_port.rsplit_once(':')
        && !h.is_empty()
        && let Ok(port) = p_str.parse::<u16>()
    {
        return Some((h.to_string(), port));
    }
    Some((host_port.to_string(), default_port))
}

/// Fast (<=350ms) TCP reachability probe for a configured proxy URL so stale/offline LAN proxies
/// (e.g. `192.168.1.5:7891` when the phone is on `192.168.0.x` Wi-Fi) never stall media playback.
pub(crate) fn probe_proxy_tcp_reachable(proxy_url: &str, timeout: Duration) -> bool {
    let Some((host, port)) = extract_proxy_host_port(proxy_url) else {
        return false;
    };
    let Ok(addrs) = (host.as_str(), port).to_socket_addrs() else {
        return false;
    };
    for addr in addrs.take(2) {
        if TcpStream::connect_timeout(&addr, timeout).is_ok() {
            return true;
        }
    }
    false
}

fn cached_proxy_reachable(proxy_url: &str) -> bool {
    let cell = PROXY_PROBE_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(g) = cell.lock()
        && let Some((ref u, ok, at)) = *g
        && u == proxy_url
        && at.elapsed() < Duration::from_secs(20)
    {
        return ok;
    }
    let ok = probe_proxy_tcp_reachable(proxy_url, Duration::from_millis(350));
    if let Ok(mut g) = cell.lock() {
        *g = Some((proxy_url.to_string(), ok, Instant::now()));
    }
    ok
}

pub fn remember_host_proxy_pref(url: &str, via_proxy: bool) {
    let host = extract_host_lower(url);
    if host.is_empty() {
        return;
    }
    let cell = HOST_PROXY_PREF.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut g) = cell.lock() {
        if g.len() > 64 {
            g.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(600));
        }
        g.insert(host, (via_proxy, Instant::now()));
    }
}

fn host_prefers_proxy(url: &str) -> bool {
    let host = extract_host_lower(url);
    if host.is_empty() {
        return false;
    }
    let cell = HOST_PROXY_PREF.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cell.lock()
        && let Some(&(pref, at)) = g.get(&host)
        && at.elapsed() < Duration::from_secs(600)
    {
        return pref;
    }
    false
}

/// Build a direct (`no_proxy`) blocking HTTP client for high-bandwidth video/audio streaming.
pub fn build_direct_media_http_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(6))
        .redirect(reqwest::redirect::Policy::limited(8))
        .build()
        .map_err(|e| format!("初始化直连媒体 HTTP 客户端失败：{e}"))
}

fn build_reachable_proxy_media_client(
    url: &str,
    timeout_secs: u64,
) -> Option<reqwest::blocking::Client> {
    let env_map = parse_env_file(std::path::Path::new(ENV_FILE_PATH));
    let proxy_url = env_pick(&env_map, &["BAIZE_PROXY_URL", "HTTPS_PROXY", "ALL_PROXY"]);
    if proxy_url.is_empty() || baize_common::should_bypass_lan_proxy(&proxy_url) {
        return None;
    }
    let no_proxy = {
        let v = env_pick(&env_map, &["BAIZE_NO_PROXY", "NO_PROXY"]);
        if v.is_empty() {
            baize_common::DEFAULT_NO_PROXY.to_string()
        } else {
            v
        }
    };
    if baize_common::host_matches_no_proxy(url, &no_proxy) {
        return None;
    }
    if !cached_proxy_reachable(&proxy_url) {
        return None;
    }
    build_http_client_for(&env_map, url, timeout_secs, false).ok()
}

/// Return ordered `(via_proxy, Client)` candidates for media streaming:
/// always tries direct first (zero proxy bottleneck & immune to stale LAN proxies),
/// falling back to a verified TCP-reachable configured proxy if direct fails.
/// Once a host succeeds via proxy, subsequent chunks prefer the proxy immediately.
pub fn media_client_candidates(
    url: &str,
    timeout_secs: u64,
) -> Result<Vec<(bool, reqwest::blocking::Client)>, String> {
    let direct = build_direct_media_http_client(timeout_secs)?;
    let proxy = build_reachable_proxy_media_client(url, timeout_secs);
    let mut out = Vec::with_capacity(2);
    if host_prefers_proxy(url) {
        if let Some(p) = proxy {
            out.push((true, p));
        }
        out.push((false, direct));
    } else {
        out.push((false, direct));
        if let Some(p) = proxy {
            out.push((true, p));
        }
    }
    Ok(out)
}

/// Apply standard browser-like media headers (`User-Agent`, optional `Referer` / `Origin`).
pub fn apply_media_headers(
    mut req: reqwest::blocking::RequestBuilder,
    headers: &[(String, String)],
) -> reqwest::blocking::RequestBuilder {
    let mut has_ua = false;
    for (k, v) in headers {
        let kl = k.trim().to_ascii_lowercase();
        if kl.is_empty() || v.trim().is_empty() {
            continue;
        }
        if kl == "user-agent" {
            has_ua = true;
        }
        req = req.header(k.trim(), v.trim());
    }
    if !has_ua {
        req = req.header("User-Agent", DEFAULT_MEDIA_UA);
    }
    req
}

/// Fetch a complete small HTTP body (playlist `.m3u8`, `.ts` segment, key, cover, etc.) with
/// direct-first + reachable-proxy failover and retries.
pub fn fetch_url_bytes(
    url: &str,
    headers: &[(String, String)],
    timeout_secs: u64,
    max_bytes: usize,
) -> Result<(Vec<u8>, String, String), String> {
    let clients = media_client_candidates(url, timeout_secs)?;
    let mut last_err = String::new();
    for (via_proxy, client) in clients {
        for attempt in 0..2 {
            let req = apply_media_headers(client.get(url), headers);
            match req.send() {
                Ok(resp) => {
                    let status = resp.status();
                    let final_url = resp.url().to_string();
                    let ct = resp
                        .headers()
                        .get(reqwest::header::CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    if !status.is_success() {
                        last_err = format!("HTTP {}", status.as_u16());
                        if status.as_u16() >= 500 || status.as_u16() == 429 {
                            std::thread::sleep(Duration::from_millis(200 * (attempt + 1) as u64));
                            continue;
                        }
                        break;
                    }
                    let mut out = Vec::new();
                    let mut limited = resp.take((max_bytes as u64).saturating_add(1));
                    limited
                        .read_to_end(&mut out)
                        .map_err(|e| format!("读取响应体失败：{e}"))?;
                    if out.len() > max_bytes {
                        return Err(format!("响应体超过上限（>{max_bytes} 字节）"));
                    }
                    if via_proxy {
                        remember_host_proxy_pref(url, true);
                    }
                    return Ok((out, final_url, ct));
                }
                Err(e) => {
                    last_err = e.to_string();
                    if attempt == 0 {
                        std::thread::sleep(Duration::from_millis(180));
                    }
                }
            }
        }
    }
    Err(format!("网络请求失败（{last_err}）：{url}"))
}

/// Resolve a relative URI against a base HTTP(S) URL (handles absolute URLs, `//host/...`,
/// `/abs/path`, and relative paths cleanly without extra crates).
pub fn resolve_relative_url(base: &str, href: &str) -> String {
    let h = href.trim();
    if h.is_empty() {
        return base.to_string();
    }
    if h.starts_with("http://") || h.starts_with("https://") {
        return h.to_string();
    }
    let Some(scheme_pos) = base.find("://") else {
        return h.to_string();
    };
    let scheme = &base[..scheme_pos];
    let after_scheme = &base[scheme_pos + 3..];
    let host_end = after_scheme
        .find(['/', '?', '#'])
        .unwrap_or(after_scheme.len());
    let origin = &base[..scheme_pos + 3 + host_end];
    if h.starts_with("//") {
        return format!("{scheme}:{h}");
    }
    if h.starts_with('/') {
        return format!("{origin}{h}");
    }
    let path_part = &after_scheme[host_end..];
    let path_no_q = path_part.split(['?', '#']).next().unwrap_or("/");
    let dir = match path_no_q.rfind('/') {
        Some(i) => &path_no_q[..=i],
        None => "/",
    };
    format!("{origin}{dir}{h}")
}

/// Parse HTTP `Content-Range: bytes <start>-<end>/<total>` total length.
pub fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let slash = header_val.rfind('/')?;
    let total_str = header_val[slash + 1..].trim();
    if total_str == "*" {
        return None;
    }
    total_str.parse::<u64>().ok()
}

struct ChunkCacheInner {
    chunks: HashMap<u64, Arc<Vec<u8>>>,
    lru: VecDeque<u64>,
    in_flight: HashSet<u64>,
}

struct HttpRangeShared {
    url: String,
    headers: Vec<(String, String)>,
    total_len: u64,
    content_type: String,
    client: reqwest::blocking::Client,
    cache: Mutex<ChunkCacheInner>,
    ready_cv: Condvar,
    prefetch_target: AtomicU64,
    prefetch_cv: Condvar,
    prefetch_lock: Mutex<()>,
    closed: AtomicBool,
}

impl HttpRangeShared {
    fn fetch_chunk_network(&self, chunk_idx: u64) -> io::Result<Vec<u8>> {
        let start = chunk_idx.saturating_mul(CHUNK_SIZE as u64);
        if start >= self.total_len {
            return Ok(Vec::new());
        }
        let end = start
            .saturating_add(CHUNK_SIZE as u64)
            .min(self.total_len)
            .saturating_sub(1);
        let expected_len = (end - start + 1) as usize;
        let range_hdr = format!("bytes={start}-{end}");

        let mut last_err = String::new();
        for attempt in 0..3 {
            if self.closed.load(Ordering::Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "stream closed"));
            }
            let req = apply_media_headers(
                self.client.get(&self.url).header("Range", &range_hdr),
                &self.headers,
            );
            match req.send() {
                Ok(mut resp) => {
                    let status = resp.status().as_u16();
                    if status == 206 {
                        let mut buf = Vec::with_capacity(expected_len);
                        if let Err(e) = resp.read_to_end(&mut buf) {
                            last_err = format!("读取分块失败：{e}");
                            std::thread::sleep(Duration::from_millis(180 * (attempt + 1) as u64));
                            continue;
                        }
                        if buf.len() > expected_len {
                            buf.truncate(expected_len);
                        }
                        return Ok(buf);
                    } else if status == 200 && chunk_idx == 0 {
                        // Server ignored Range and returned full body from 0: read just first chunk
                        let mut buf = vec![0u8; expected_len];
                        let mut got = 0usize;
                        while got < expected_len {
                            match resp.read(&mut buf[got..]) {
                                Ok(0) => break,
                                Ok(n) => got += n,
                                Err(_) => break,
                            }
                        }
                        buf.truncate(got);
                        return Ok(buf);
                    } else {
                        last_err = format!("HTTP {status} for {range_hdr}");
                        if status >= 500 || status == 429 {
                            std::thread::sleep(Duration::from_millis(250 * (attempt + 1) as u64));
                            continue;
                        }
                        break;
                    }
                }
                Err(e) => {
                    last_err = e.to_string();
                    std::thread::sleep(Duration::from_millis(200 * (attempt + 1) as u64));
                }
            }
        }
        Err(io::Error::new(
            io::ErrorKind::Other,
            format!("HTTP Range 获取失败（{last_err}）"),
        ))
    }

    /// Single-flight chunk loader: if another thread (video/audio/prefetcher) is already fetching
    /// `chunk_idx`, waits on the condvar instead of issuing a duplicate HTTP request!
    fn get_chunk(self: &Arc<Self>, chunk_idx: u64) -> io::Result<Arc<Vec<u8>>> {
        let mut guard = self.cache.lock().unwrap();
        loop {
            if let Some(buf) = guard.chunks.get(&chunk_idx) {
                return Ok(Arc::clone(buf));
            }
            if guard.in_flight.contains(&chunk_idx) {
                if self.closed.load(Ordering::Relaxed) {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "stream closed"));
                }
                guard = self.ready_cv.wait(guard).unwrap();
                continue;
            }
            guard.in_flight.insert(chunk_idx);
            break;
        }
        drop(guard);

        let res = self.fetch_chunk_network(chunk_idx);

        let mut guard = self.cache.lock().unwrap();
        guard.in_flight.remove(&chunk_idx);
        let out = match res {
            Ok(data) => {
                let arc = Arc::new(data);
                guard.chunks.insert(chunk_idx, Arc::clone(&arc));
                guard.lru.push_back(chunk_idx);
                while guard.chunks.len() > MAX_CACHED_CHUNKS {
                    if let Some(evict) = guard.lru.pop_front() {
                        if evict != chunk_idx {
                            guard.chunks.remove(&evict);
                        }
                    } else {
                        break;
                    }
                }
                Ok(arc)
            }
            Err(e) => Err(e),
        };
        self.ready_cv.notify_all();
        out
    }

    fn trigger_prefetch(&self, next_chunk: u64) {
        self.prefetch_target.store(next_chunk, Ordering::Release);
        self.prefetch_cv.notify_one();
    }
}

/// Seekable HTTP Range reader implementing `Read + Seek + MediaSource`, safe to clone across
/// video and audio decode threads while sharing a single bounded chunk cache + prefetcher.
pub struct HttpRangeReader {
    shared: Arc<HttpRangeShared>,
    pos: u64,
    is_owner: bool,
}

impl HttpRangeReader {
    /// Open an HTTP(S) media resource via a fast initial `Range` probe (direct-first with
    /// reachable-proxy failover). Pre-warms chunk 0 (`ftyp` + `moov`) in 1 RTT.
    pub fn open(url: &str, headers: &[(String, String)]) -> Result<Self, String> {
        let candidates = media_client_candidates(url, 30)?;
        let probe_range = format!("bytes=0-{}", INITIAL_PROBE_LEN - 1);
        let mut last_err = String::new();
        let mut opened: Option<(reqwest::blocking::Client, reqwest::blocking::Response)> = None;
        for (via_proxy, client) in candidates {
            let req = apply_media_headers(
                client.get(url).header("Range", &probe_range),
                headers,
            );
            match req.send() {
                Ok(resp) => {
                    let st = resp.status().as_u16();
                    if st == 206 || st == 200 {
                        if via_proxy {
                            remember_host_proxy_pref(url, true);
                        }
                        opened = Some((client, resp));
                        break;
                    }
                    last_err = format!("在线视频服务器返回 HTTP {st}");
                }
                Err(e) => last_err = format!("连接在线视频失败：{e}"),
            }
        }
        let (client, resp) = opened.ok_or_else(|| {
            if last_err.is_empty() {
                "连接在线视频失败".into()
            } else {
                last_err
            }
        })?;
        let status = resp.status().as_u16();
        let final_url = resp.url().to_string();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        let total_len = if status == 206 {
            resp.headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_total)
                .or_else(|| resp.content_length())
        } else {
            resp.content_length()
        }
        .ok_or_else(|| "在线视频未返回内容长度，无法 Range 定位".to_string())?;

        if total_len == 0 {
            return Err("在线视频内容为空（0 字节）".into());
        }

        // Read the initial probe bytes (up to CHUNK_SIZE if small file)
        let want_init = (total_len as usize).min(INITIAL_PROBE_LEN);
        let mut init_buf = Vec::with_capacity(want_init);
        let mut limited = resp.take(want_init as u64);
        limited
            .read_to_end(&mut init_buf)
            .map_err(|e| format!("读取在线视频头部失败：{e}"))?;

        let mut chunks = HashMap::new();
        let mut lru = VecDeque::new();
        // If total file <= INITIAL_PROBE_LEN, chunk 0 is already 100% complete!
        if init_buf.len() as u64 >= total_len || init_buf.len() >= CHUNK_SIZE {
            chunks.insert(0, Arc::new(init_buf));
            lru.push_back(0);
        }

        let shared = Arc::new(HttpRangeShared {
            url: final_url,
            headers: headers.to_vec(),
            total_len,
            content_type,
            client,
            cache: Mutex::new(ChunkCacheInner {
                chunks,
                lru,
                in_flight: HashSet::new(),
            }),
            ready_cv: Condvar::new(),
            prefetch_target: AtomicU64::new(u64::MAX),
            prefetch_cv: Condvar::new(),
            prefetch_lock: Mutex::new(()),
            closed: AtomicBool::new(false),
        });

        // Spawn lightweight background prefetcher (reads ahead 2 sequential 512 KiB chunks)
        let pf = Arc::clone(&shared);
        let _ = std::thread::Builder::new()
            .name("baize-http-pf".into())
            .spawn(move || {
                let max_chunk = pf.total_len.saturating_sub(1) / CHUNK_SIZE as u64;
                while !pf.closed.load(Ordering::Relaxed) {
                    let target = pf.prefetch_target.swap(u64::MAX, Ordering::AcqRel);
                    if target == u64::MAX {
                        let g = pf.prefetch_lock.lock().unwrap();
                        let _ = pf.prefetch_cv.wait_timeout(g, Duration::from_millis(250));
                        continue;
                    }
                    for delta in 0..PREFETCH_AHEAD {
                        if pf.closed.load(Ordering::Relaxed) {
                            return;
                        }
                        // Abort stale prefetch immediately if reader jumped elsewhere (Seek!)
                        if pf.prefetch_target.load(Ordering::Acquire) != u64::MAX {
                            break;
                        }
                        let cidx = target.saturating_add(delta);
                        if cidx > max_chunk {
                            break;
                        }
                        let already = pf
                            .cache
                            .lock()
                            .map(|g| g.chunks.contains_key(&cidx) || g.in_flight.contains(&cidx))
                            .unwrap_or(true);
                        if !already {
                            let _ = pf.get_chunk(cidx);
                        }
                    }
                }
            });

        Ok(Self {
            shared,
            pos: 0,
            is_owner: true,
        })
    }

    /// Create an independent seek cursor sharing the exact same underlying HTTP chunk cache.
    pub fn clone_handle(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
            pos: 0,
            is_owner: false,
        }
    }

    pub fn total_len(&self) -> u64 {
        self.shared.total_len
    }

    pub fn content_type(&self) -> &str {
        &self.shared.content_type
    }

    pub fn final_url(&self) -> &str {
        &self.shared.url
    }

    /// Signal the background prefetcher to stop when playback ends.
    pub fn close_shared(&self) {
        self.shared.closed.store(true, Ordering::Release);
        self.shared.prefetch_cv.notify_all();
        self.shared.ready_cv.notify_all();
    }
}

impl Drop for HttpRangeReader {
    fn drop(&mut self) {
        if self.is_owner {
            // Only signal shutdown when no other strong handles remain
            if Arc::strong_count(&self.shared) <= 2 {
                self.close_shared();
            }
        }
    }
}

impl Read for HttpRangeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.pos >= self.shared.total_len {
            return Ok(0);
        }
        let chunk_idx = self.pos / CHUNK_SIZE as u64;
        let chunk_off = (self.pos % CHUNK_SIZE as u64) as usize;
        let chunk = self.shared.get_chunk(chunk_idx)?;
        if chunk_off >= chunk.len() {
            return Ok(0);
        }
        let avail = chunk.len() - chunk_off;
        let take = avail.min(buf.len());
        buf[..take].copy_from_slice(&chunk[chunk_off..chunk_off + take]);
        self.pos += take as u64;

        // Kick off non-blocking prefetch for next chunk once we cross into this chunk
        let next_chunk = (self.pos / CHUNK_SIZE as u64).saturating_add(1);
        if next_chunk.saturating_mul(CHUNK_SIZE as u64) < self.shared.total_len {
            self.shared.trigger_prefetch(next_chunk);
        }
        Ok(take)
    }
}

impl Seek for HttpRangeReader {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let next: i128 = match style {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::Current(d) => self.pos as i128 + d as i128,
            SeekFrom::End(d) => self.shared.total_len as i128 + d as i128,
        };
        if next < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid seek before start of HTTP stream",
            ));
        }
        self.pos = (next as u64).min(self.shared.total_len);
        Ok(self.pos)
    }
}

impl MediaSource for HttpRangeReader {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.shared.total_len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn resolve_relative_url_and_parse_content_range_handle_edge_cases() {
        assert_eq!(
            resolve_relative_url("https://cdn.example.com/live/a/index.m3u8?k=1", "seg01.ts"),
            "https://cdn.example.com/live/a/seg01.ts"
        );
        assert_eq!(
            resolve_relative_url("https://cdn.example.com/live/a/index.m3u8", "/root/seg.ts"),
            "https://cdn.example.com/root/seg.ts"
        );
        assert_eq!(
            resolve_relative_url("https://cdn.example.com/a/b.html", "//img.cdn.com/p.jpg"),
            "https://img.cdn.com/p.jpg"
        );
        assert_eq!(
            resolve_relative_url("https://a.com/x", "https://b.com/y.mp4"),
            "https://b.com/y.mp4"
        );
        assert_eq!(parse_content_range_total("bytes 0-1023/498389939"), Some(498389939));
        assert_eq!(parse_content_range_total("bytes 0-1023/*"), None);
    }

    #[test]
    fn http_range_reader_reads_seeks_and_shares_cache_over_loopback() {
        // Synthetic 2.4 MiB deterministic payload spanning 3x 1 MiB chunks over loopback
        let payload: Vec<u8> = (0..(2400 * 1024usize)).map(|i| (i.wrapping_mul(31) & 0xFF) as u8).collect();
        let payload_srv = Arc::new(payload.clone());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_c = Arc::clone(&stop);
        let req_count = Arc::new(AtomicU64::new(0));
        let req_c = Arc::clone(&req_count);

        listener.set_nonblocking(true).unwrap();
        let srv = std::thread::spawn(move || {
            while !stop_c.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut hdr = vec![0u8; 4096];
                        let n = stream.read(&mut hdr).unwrap_or(0);
                        let text = String::from_utf8_lossy(&hdr[..n]);
                        req_c.fetch_add(1, Ordering::Relaxed);
                        let total = payload_srv.len();
                        let mut start = 0usize;
                        let mut end = total - 1;
                        let mut is_range = false;
                        for line in text.lines() {
                            if let Some(rest) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                                is_range = true;
                                let mut parts = rest.trim().split('-');
                                start = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
                                end = parts
                                    .next()
                                    .and_then(|s| s.parse().ok())
                                    .unwrap_or(total - 1)
                                    .min(total - 1);
                            }
                        }
                        let body = &payload_srv[start..=end];
                        let resp_hdr = if is_range {
                            format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            )
                        } else {
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                            )
                        };
                        let _ = stream.write_all(resp_hdr.as_bytes());
                        let _ = stream.write_all(body);
                    }
                    Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        let url = format!("http://127.0.0.1:{}/demo.mp4", addr.port());
        let mut r1 = HttpRangeReader::open(&url, &[]).expect("open http range reader");
        assert_eq!(r1.total_len(), payload.len() as u64);
        assert_eq!(r1.content_type(), "video/mp4");

        // Positive 1: seek across chunk boundary (1.5 MiB into file -> chunk 1) and read exact bytes
        r1.seek(SeekFrom::Start(1500 * 1024)).unwrap();
        let mut buf = vec![0u8; 4096];
        r1.read_exact(&mut buf).unwrap();
        assert_eq!(buf, payload[1500 * 1024..1500 * 1024 + 4096]);

        // Positive 2: cloned audio handle reads from the SAME cached chunk without extra HTTP req
        let mut r2 = r1.clone_handle();
        let before_reqs = req_count.load(Ordering::Relaxed);
        r2.seek(SeekFrom::Start(1500 * 1024 + 128)).unwrap();
        let mut buf2 = vec![0u8; 1024];
        r2.read_exact(&mut buf2).unwrap();
        assert_eq!(buf2, payload[1500 * 1024 + 128..1500 * 1024 + 1152]);
        assert_eq!(req_count.load(Ordering::Relaxed), before_reqs);

        // Negative: seek before start fails with InvalidInput
        assert!(r1.seek(SeekFrom::Current(-10_000_000)).is_err());

        r1.close_shared();
        stop.store(true, Ordering::Relaxed);
        let _ = srv.join();
    }

    #[test]
    fn proxy_url_parsing_and_tcp_reachability_positive_and_negative() {
        assert_eq!(
            extract_proxy_host_port("socks5h://192.168.1.5:7891"),
            Some(("192.168.1.5".into(), 7891))
        );
        assert_eq!(
            extract_proxy_host_port("http://user:pass@127.0.0.1:7890/"),
            Some(("127.0.0.1".into(), 7890))
        );
        assert_eq!(
            extract_proxy_host_port("http://[::1]:8800"),
            Some(("::1".into(), 8800))
        );
        assert_eq!(extract_proxy_host_port("not-a-proxy-url"), None);

        // Positive: bound loopback TCP listener is detected reachable
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(probe_proxy_tcp_reachable(
            &format!("socks5h://127.0.0.1:{port}"),
            Duration::from_millis(250),
        ));
        drop(listener);

        // Negative: closed/unbound loopback port is immediately detected unreachable
        assert!(!probe_proxy_tcp_reachable(
            &format!("socks5h://127.0.0.1:{port}"),
            Duration::from_millis(250),
        ));
    }
}
