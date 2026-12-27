//! Shared utilities for outbound WebSocket & QR-registration channel legs
//! (`wecom`, `feishu`, `dingtalk`).

use crate::vocab::{CarrierError, CarrierResult};
use reqwest::Client;
use serde::Serialize;
use std::collections::HashMap;
use std::future::Future;
use std::net::IpAddr;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Cached OAuth/tenant access token with monotonic expiry.
#[derive(Debug, Clone)]
pub struct CachedToken {
    pub token: String,
    pub expires_at: Instant,
}

/// Return a valid cached token, or invoke `fetch` to refresh `(token, expire_secs)`.
pub async fn get_cached_token<F, Fut>(
    slot: &Mutex<Option<CachedToken>>,
    refresh_ahead: Duration,
    fetch: F,
) -> CarrierResult<String>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = CarrierResult<(String, u64)>>,
{
    if let Some(ref cached) = *slot.lock().unwrap_or_else(|e| e.into_inner()) {
        if Instant::now() + refresh_ahead < cached.expires_at {
            return Ok(cached.token.clone());
        }
    }
    let (token, expire_secs) = fetch().await?;
    let ttl = Duration::from_secs(expire_secs.max(60));
    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(CachedToken {
        token: token.clone(),
        expires_at: Instant::now() + ttl,
    });
    Ok(token)
}

/// Bounded TTL deduplication cache for inbound platform message IDs.
pub struct InboundDedup {
    ttl: Duration,
    max_entries: usize,
    seen: Mutex<HashMap<String, Instant>>,
}

impl InboundDedup {
    pub fn new(ttl: Duration, max_entries: usize) -> Self {
        Self {
            ttl,
            max_entries,
            seen: Mutex::new(HashMap::new()),
        }
    }

    /// Returns `true` if `key` has NOT been seen within TTL (and records it).
    /// Returns `false` if duplicate.
    pub fn check(&self, key: &str) -> bool {
        if key.is_empty() {
            return true;
        }
        let now = Instant::now();
        let mut map = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(&ts) = map.get(key) {
            if now.duration_since(ts) < self.ttl {
                return false;
            }
        }
        if map.len() >= self.max_entries {
            map.retain(|_, ts| now.duration_since(*ts) < self.ttl);
            if map.len() >= self.max_entries {
                map.clear();
            }
        }
        map.insert(key.to_string(), now);
        true
    }
}

/// Build a mobile-hardened HTTP/1.1 client (no ambient proxy, explicit connect/request
/// timeouts, short idle pool so Wi-Fi hiccups shed half-open sockets promptly).
pub fn build_mobile_http_client(redirect_none: bool) -> Client {
    let mut b = Client::builder()
        .no_proxy()
        .http1_only()
        .pool_max_idle_per_host(2)
        .pool_idle_timeout(Duration::from_secs(20))
        .tcp_nodelay(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30));
    if redirect_none {
        b = b.redirect(reqwest::redirect::Policy::none());
    }
    b.build().unwrap_or_else(|_| Client::new())
}

/// Build an HTTP client with cookie jar enabled (required by WeCom/Feishu/DingTalk QR flows).
pub fn build_http_client() -> Client {
    Client::builder()
        .no_proxy()
        .http1_only()
        .cookie_store(true)
        .pool_max_idle_per_host(2)
        .pool_idle_timeout(Duration::from_secs(20))
        .tcp_nodelay(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| Client::new())
}

/// Current Unix timestamp in seconds.
pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Lightweight SSRF guard for server-supplied callback/response URLs:
/// requires `https://` with a non-private, non-loopback public host.
pub fn validate_https_url(url: &str) -> CarrierResult<()> {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .ok_or_else(|| CarrierError::InvalidInput("response_url must use https://".into()))?;
    if rest.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return Err(CarrierError::InvalidInput("invalid response_url".into()));
    }
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(CarrierError::InvalidInput(
            "response_url authority rejected".into(),
        ));
    }
    let host = if authority.starts_with('[') {
        authority
            .trim_start_matches('[')
            .split(']')
            .next()
            .unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let lower = host.to_ascii_lowercase();
    if lower.is_empty()
        || lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
    {
        return Err(CarrierError::InvalidInput(format!(
            "blocked private host: {host}"
        )));
    }
    if let Ok(ip) = lower.parse::<IpAddr>() {
        let blocked = match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_broadcast()
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
        if blocked {
            return Err(CarrierError::InvalidInput(format!(
                "blocked private IP: {ip}"
            )));
        }
    }
    Ok(())
}

/// Atomically persist a JSON session file with `0600` permissions on Unix.
pub fn atomic_write_json_0600<T: Serialize>(path: &Path, val: &T) -> CarrierResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(val)
        .map_err(|e| CarrierError::Serialization(format!("serialize session: {e}")))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Detect basic image MIME type from leading magic bytes.
pub fn detect_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 8 && bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        "image/png"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        "image/gif"
    } else {
        "image/jpeg"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedup_blocks_repeats_and_accepts_distinct() {
        let d = InboundDedup::new(Duration::from_secs(60), 4);
        assert!(d.check("m1"));
        assert!(!d.check("m1"));
        assert!(d.check("m2"));
        assert!(d.check(""));
    }

    #[test]
    fn validate_https_url_allows_public_and_blocks_ssrf() {
        assert!(validate_https_url("https://qyapi.weixin.qq.com/cgi-bin/resp?k=1").is_ok());
        assert!(validate_https_url("http://qyapi.weixin.qq.com/x").is_err());
        assert!(validate_https_url("https://127.0.0.1/admin").is_err());
        assert!(validate_https_url("https://10.0.0.1/internal").is_err());
        assert!(validate_https_url("https://169.254.169.254/latest").is_err());
        assert!(validate_https_url("https://localhost:8080/x").is_err());
        assert!(validate_https_url("https://evil@qyapi.weixin.qq.com/x").is_err());
    }
}
