//! Free OpenAI-compatible Cloud ASR client (SiliconFlow SenseVoiceSmall / Groq Whisper / Custom)
//! with ordered failover chain, automatic SOCKS5 proxy detection + cached HTTP client, and
//! secret-scrubbed error handling.

use std::fs;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use crate::asr_text::{asr_text_ok, tidy_asr_text};
use crate::audio::local_asr_ready;

// ---------------- 免费云端 OpenAI 兼容 ASR（方案 A：硅基流动 / Groq / 自定义）----------------

pub const SILICONFLOW_ASR_URL: &str = "https://api.siliconflow.cn/v1/audio/transcriptions";
pub const SILICONFLOW_ASR_MODEL: &str = "FunAudioLLM/SenseVoiceSmall";
pub const GROQ_ASR_URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";
pub const GROQ_ASR_MODEL: &str = "whisper-large-v3-turbo";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudAsrConfig {
    pub provider: String, // "siliconflow" | "groq" | "openai" | "custom"
    pub url: String,
    pub model: String,
    pub api_key: String,
    pub language: String,
}

impl CloudAsrConfig {
    /// Resolve free cloud ASR configuration from `/home/ui/voice.toml` + process env + `/etc/aginx/env`.
    /// Keys live strictly in `/etc/aginx/env` (never in `voice.toml` or logs).
    pub fn resolve(vcfg: &crate::wake::VoiceConfig) -> Option<Self> {
        let env_file_map = read_env_file("/etc/aginx/env");
        Self::resolve_with_env(vcfg, |k| {
            std::env::var(k)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| env_file_map.get(k).cloned())
        })
    }

    pub fn resolve_with_env<F>(vcfg: &crate::wake::VoiceConfig, get_env: F) -> Option<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let clean = |opt: Option<String>| -> Option<String> {
            opt.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        };
        let pick = |toml_v: &str, env_k: &str, default_v: &str| -> String {
            if !toml_v.trim().is_empty() {
                return toml_v.trim().to_string();
            }
            if let Some(ev) = clean(get_env(env_k)) {
                return ev;
            }
            default_v.to_string()
        };

        let prov = vcfg.asr_provider.trim().to_ascii_lowercase();
        if prov == "local" {
            return None;
        }

        let sf_key = clean(get_env("SILICONFLOW_API_KEY"));
        let groq_key = clean(get_env("GROQ_API_KEY"));
        let generic_key = clean(get_env("BAIZE_ASR_API_KEY")).or_else(|| clean(get_env("OPENAI_API_KEY")));
        let generic_url = clean(get_env("BAIZE_ASR_URL"));

        let (resolved_prov, url, model, api_key) = match prov.as_str() {
            "siliconflow" => {
                let key = sf_key.or(generic_key)?;
                (
                    "siliconflow".to_string(),
                    pick(&vcfg.asr_url, "BAIZE_ASR_URL", SILICONFLOW_ASR_URL),
                    pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", SILICONFLOW_ASR_MODEL),
                    key,
                )
            }
            "groq" => {
                let key = groq_key.or(generic_key)?;
                (
                    "groq".to_string(),
                    pick(&vcfg.asr_url, "BAIZE_ASR_URL", GROQ_ASR_URL),
                    pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", GROQ_ASR_MODEL),
                    key,
                )
            }
            "openai" | "custom" => {
                let url = pick(&vcfg.asr_url, "BAIZE_ASR_URL", "");
                if url.is_empty() {
                    return None;
                }
                let key = generic_key.or(sf_key).or(groq_key)?;
                (
                    prov,
                    url,
                    pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", "whisper-1"),
                    key,
                )
            }
            _ => {
                // "auto": explicit BAIZE_ASR_URL > SiliconFlow (domestic free) > Groq (free Whisper)
                if let (Some(u), Some(k)) = (generic_url, generic_key.clone()) {
                    (
                        "custom".to_string(),
                        if !vcfg.asr_url.trim().is_empty() {
                            vcfg.asr_url.trim().to_string()
                        } else {
                            u
                        },
                        pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", "whisper-1"),
                        k,
                    )
                } else if let Some(k) = sf_key {
                    (
                        "siliconflow".to_string(),
                        pick(&vcfg.asr_url, "BAIZE_ASR_URL", SILICONFLOW_ASR_URL),
                        pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", SILICONFLOW_ASR_MODEL),
                        k,
                    )
                } else {
                    let k = groq_key?;
                    (
                        "groq".to_string(),
                        pick(&vcfg.asr_url, "BAIZE_ASR_URL", GROQ_ASR_URL),
                        pick(&vcfg.asr_model, "BAIZE_ASR_MODEL", GROQ_ASR_MODEL),
                        k,
                    )
                }
            }
        };

        Some(CloudAsrConfig {
            provider: resolved_prov,
            url,
            model,
            api_key,
            language: vcfg.asr_language.trim().to_string(),
        })
    }

    /// Resolve ordered fallback chain of configured free cloud ASR providers (primary -> secondary).
    /// When `asr_provider = "auto"` and BOTH SiliconFlow & Groq keys are configured, returns both so
    /// a transient 429 / geo-block / outage on one seamlessly fails over to the other!
    pub fn resolve_chain(vcfg: &crate::wake::VoiceConfig) -> Vec<Self> {
        let env_file_map = read_env_file("/etc/aginx/env");
        Self::resolve_chain_with_env(vcfg, |k| {
            std::env::var(k)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| env_file_map.get(k).cloned())
        })
    }

    pub fn resolve_chain_with_env<F>(vcfg: &crate::wake::VoiceConfig, get_env: F) -> Vec<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut chain = Vec::new();
        let Some(primary) = Self::resolve_with_env(vcfg, &get_env) else {
            return chain;
        };
        let prov = vcfg.asr_provider.trim().to_ascii_lowercase();
        let primary_prov = primary.provider.clone();
        chain.push(primary);

        // Only attach secondary cloud failover in "auto" mode (explicit provider honors user choice)
        if prov == "auto" || prov.is_empty() {
            let clean = |k: &str| {
                get_env(k)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            };
            if primary_prov != "groq"
                && let Some(k) = clean("GROQ_API_KEY") {
                    chain.push(CloudAsrConfig {
                        provider: "groq".into(),
                        url: GROQ_ASR_URL.into(),
                        model: GROQ_ASR_MODEL.into(),
                        api_key: k,
                        language: vcfg.asr_language.trim().to_string(),
                    });
                }
            if primary_prov != "siliconflow"
                && let Some(k) = clean("SILICONFLOW_API_KEY") {
                    chain.push(CloudAsrConfig {
                        provider: "siliconflow".into(),
                        url: SILICONFLOW_ASR_URL.into(),
                        model: SILICONFLOW_ASR_MODEL.into(),
                        api_key: k,
                        language: vcfg.asr_language.trim().to_string(),
                    });
                }
        }
        chain
    }

    pub fn describe(&self) -> String {
        format!("{}:{}", self.provider, self.model)
    }
}

/// True when EITHER a free cloud ASR backend is configured OR local `aginx-asr` is installed.
/// Allows devices with ZERO local ASR binary/model to run full wake + PTT + voice input!
pub fn asr_backend_ready(vcfg: &crate::wake::VoiceConfig) -> bool {
    CloudAsrConfig::resolve(vcfg).is_some() || local_asr_ready()
}

fn read_env_file(path: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return map;
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let body = trimmed.strip_prefix("export ").unwrap_or(trimmed).trim();
        if let Some((k, v)) = body.split_once('=') {
            let key = k.trim();
            let val = v
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .trim()
                .to_string();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key.to_string(), val);
            }
        }
    }
    map
}

/// Choose proxy URI for a Cloud ASR target:
/// - Explicit `BAIZE_ASR_PROXY` / `ALL_PROXY` / `HTTPS_PROXY` wins (set `"none"` to force direct);
/// - Domestic `.cn` endpoints (e.g. SiliconFlow) stay direct IPv4 for lowest latency;
/// - Overseas endpoints (e.g. Groq / OpenAI) auto-detect local `socks5h://127.0.0.1:8800`
///   (same convention as `diting` on Pixel 5) so geo-blocked APIs work out of the box!
fn resolve_asr_proxy_uri(cfg: &CloudAsrConfig) -> Option<String> {
    let env_map = read_env_file("/etc/aginx/env");
    let get = |k: &str| {
        std::env::var(k)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| env_map.get(k).cloned())
    };
    if let Some(explicit) = get("BAIZE_ASR_PROXY") {
        let t = explicit.trim();
        if t.eq_ignore_ascii_case("none")
            || t.eq_ignore_ascii_case("direct")
            || baize_common::should_bypass_lan_proxy(t)
        {
            return None;
        }
        return Some(t.to_string());
    }
    let is_local_or_cn = cfg.url.contains("127.0.0.1")
        || cfg.url.contains("localhost")
        || cfg.url.contains(".cn/")
        || cfg.provider == "siliconflow";
    if is_local_or_cn {
        return None;
    }
    if let Some(p) = get("ALL_PROXY").or_else(|| get("HTTPS_PROXY")) {
        let t = p.trim();
        if !t.is_empty()
            && !t.eq_ignore_ascii_case("none")
            && !baize_common::should_bypass_lan_proxy(t)
        {
            return Some(t.to_string());
        }
    }
    if baize_common::local_socks_proxy_open(baize_common::DEFAULT_SOCKS_PROXY_ADDR) {
        return Some(baize_common::DEFAULT_SOCKS_PROXY_URL.to_string());
    }
    None
}

fn asr_http_agent_direct() -> &'static ureq::Agent {
    static DIRECT: OnceLock<ureq::Agent> = OnceLock::new();
    DIRECT.get_or_init(|| {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .ip_family(ureq::config::IpFamily::Ipv4Only)
            .timeout_connect(Some(Duration::from_secs(8)))
            .timeout_recv_body(Some(Duration::from_secs(20)))
            .build();
        ureq::Agent::new_with_config(config)
    })
}

/// Cache proxied `ureq::Agent` keyed by proxy URI so repeated overseas ASR calls
/// (e.g. Groq over `socks5h://127.0.0.1:8800`) reuse TLS config and pooled connections
/// instead of allocating a fresh agent on every utterance.
/// Returns `Some((agent, cache_hit))`, or `None` when `proxy_uri` is invalid.
pub(crate) fn cached_proxied_agent(proxy_uri: &str) -> Option<(ureq::Agent, bool)> {
    static PROXIED: OnceLock<Mutex<Option<(String, ureq::Agent)>>> = OnceLock::new();
    let slot = PROXIED.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((cached_uri, agent)) = guard.as_ref()
        && cached_uri == proxy_uri {
            return Some((agent.clone(), true));
        }
    let proxy = ureq::Proxy::new(proxy_uri).ok()?;
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .proxy(Some(proxy))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_body(Some(Duration::from_secs(20)))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    *guard = Some((proxy_uri.to_string(), agent.clone()));
    Some((agent, false))
}

fn asr_http_agent_for(cfg: &CloudAsrConfig) -> ureq::Agent {
    if let Some(proxy_uri) = resolve_asr_proxy_uri(cfg)
        && let Some((agent, _hit)) = cached_proxied_agent(&proxy_uri) {
            return agent;
        }
    asr_http_agent_direct().clone()
}

/// Build an RFC 7578 `multipart/form-data` payload for OpenAI-compatible `/v1/audio/transcriptions`.
pub fn build_asr_multipart(
    boundary: &str,
    wav: &[u8],
    cfg: &CloudAsrConfig,
    wake_word: &str,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(wav.len() + 512);

    // File part
    out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    out.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\n\
          Content-Type: audio/wav\r\n\r\n",
    );
    out.extend_from_slice(wav);
    out.extend_from_slice(b"\r\n");

    let mut push_field = |name: &str, value: &str| {
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                .as_bytes(),
        );
    };

    push_field("model", &cfg.model);

    // SiliconFlow SenseVoiceSmall strictly wants only `file` + `model`;
    // Groq / OpenAI Whisper benefit from `response_format`, `language`, and a short vocabulary `prompt`.
    if cfg.provider != "siliconflow" {
        push_field("response_format", "json");
        if !cfg.language.is_empty() {
            push_field("language", &cfg.language);
        }
        let ww = if wake_word.trim().is_empty() {
            "小白泽"
        } else {
            wake_word.trim()
        };
        let prompt = format!("{ww}、白泽、数独、极速飞车、Claude Code、Grok、恢复主屏、应用桌面");
        push_field("prompt", &prompt);
    }

    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    out
}

/// Transcribe 16kHz mono WAV via free OpenAI-compatible Cloud ASR (SiliconFlow / Groq / Custom).
/// Never leaks `cfg.api_key` into returned error strings.
pub fn cloud_asr(wav: &[u8], cfg: &CloudAsrConfig, wake_word: &str) -> Result<String, String> {
    if wav.len() < 44 {
        return Err("cloud asr: wav too short".into());
    }
    let boundary = "----BaizeAsrBoundary9f3a2c71";
    let body = build_asr_multipart(boundary, wav, cfg, wake_word);
    let content_type = format!("multipart/form-data; boundary={boundary}");

    let resp = asr_http_agent_for(cfg)
        .post(&cfg.url)
        .header("Authorization", &format!("Bearer {}", cfg.api_key))
        .header("User-Agent", "baize-voice/0.2")
        .header("Content-Type", &content_type)
        .send(&body[..])
        .map_err(|e| format!("cloud asr ({}) request failed: {e}", cfg.provider))?;

    let status = resp.status().as_u16();
    let txt = resp
        .into_body()
        .read_to_string()
        .map_err(|e| format!("cloud asr ({}) read body failed: {e}", cfg.provider))?;

    if status != 200 {
        // Redact API key BEFORE truncating so a key crossing the 180-char boundary never leaks its prefix.
        let scrubbed = if cfg.api_key.is_empty() {
            txt
        } else {
            txt.replace(&cfg.api_key, "***")
        };
        let preview: String = scrubbed.chars().take(180).collect();
        return Err(format!("cloud asr ({}) http {status}: {preview}", cfg.provider));
    }

    let v: serde_json::Value = serde_json::from_str(&txt)
        .map_err(|e| format!("cloud asr ({}) invalid json: {e}", cfg.provider))?;
    let raw_text = v
        .get("text")
        .and_then(|t| t.as_str())
        .ok_or_else(|| format!("cloud asr ({}) missing text field", cfg.provider))?;

    let clean = tidy_asr_text(raw_text);
    if !asr_text_ok(&clean) {
        return Err(format!("cloud asr ({}) unusable {clean:?}", cfg.provider));
    }
    Ok(clean)
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::wav_wrap;

    #[test]
    fn cloud_asr_config_resolves_siliconflow_groq_and_respects_local_override() {
        let mut vcfg = crate::wake::VoiceConfig::default();

        // Auto picks SiliconFlow when SILICONFLOW_API_KEY is present
        let sf = CloudAsrConfig::resolve_with_env(&vcfg, |k| match k {
            "SILICONFLOW_API_KEY" => Some("sf-test-key".into()),
            _ => None,
        })
        .expect("siliconflow auto resolved");
        assert_eq!(sf.provider, "siliconflow");
        assert_eq!(sf.url, SILICONFLOW_ASR_URL);
        assert_eq!(sf.model, SILICONFLOW_ASR_MODEL);

        // Auto picks Groq when only GROQ_API_KEY is present
        let gq = CloudAsrConfig::resolve_with_env(&vcfg, |k| match k {
            "GROQ_API_KEY" => Some("gsk-test-key".into()),
            _ => None,
        })
        .expect("groq auto resolved");
        assert_eq!(gq.provider, "groq");
        assert_eq!(gq.url, GROQ_ASR_URL);
        assert_eq!(gq.model, GROQ_ASR_MODEL);

        // Negative: explicit asr_provider = "local" disables cloud even if keys exist
        vcfg.asr_provider = "local".into();
        assert!(CloudAsrConfig::resolve_with_env(&vcfg, |k| match k {
            "SILICONFLOW_API_KEY" => Some("sf-test-key".into()),
            _ => None,
        })
        .is_none());

        // Negative: auto with no keys returns None (graceful local fallback)
        vcfg.asr_provider = "auto".into();
        assert!(CloudAsrConfig::resolve_with_env(&vcfg, |_| None).is_none());

        // Positive: when BOTH SiliconFlow and Groq keys exist in auto mode, chain includes both for failover!
        let chain = CloudAsrConfig::resolve_chain_with_env(&vcfg, |k| match k {
            "SILICONFLOW_API_KEY" => Some("sf-key".into()),
            "GROQ_API_KEY" => Some("gsk-key".into()),
            _ => None,
        });
        assert_eq!(chain.len(), 2);
        assert_eq!(chain[0].provider, "siliconflow");
        assert_eq!(chain[1].provider, "groq");
    }

    #[test]
    fn cloud_asr_multipart_roundtrip_positive_and_negative_http_error() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let wav = wav_wrap(&vec![0u8; 3200], 16_000, 1);
        let secret = "sk-super-secret-do-not-leak";

        // 1. Positive: real local HTTP server accepts multipart POST and returns {"text": "..."}
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            // Read headers + body until Content-Length satisfied
            let mut content_len = 0usize;
            let mut hdr_end = None;
            while let Ok(n) = s.read(&mut buf) {
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
                if hdr_end.is_none()
                    && let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        hdr_end = Some(pos + 4);
                        let hdr_s = String::from_utf8_lossy(&req[..pos]);
                        for line in hdr_s.lines() {
                            if let Some((k, v)) = line.split_once(':')
                                && k.trim().eq_ignore_ascii_case("content-length") {
                                    content_len = v.trim().parse().unwrap_or(0);
                                }
                        }
                    }
                if let Some(he) = hdr_end
                    && req.len() >= he + content_len {
                        break;
                    }
            }
            let req_str = String::from_utf8_lossy(&req);
            let req_low = req_str.to_ascii_lowercase();
            assert!(req_str.contains("POST /v1/audio/transcriptions HTTP/1.1"));
            assert!(req_low.contains("authorization: bearer sk-super-secret-do-not-leak"));
            assert!(req_low.contains("multipart/form-data; boundary="));
            assert!(req_str.contains("FunAudioLLM/SenseVoiceSmall"));
            assert!(req_str.contains("filename=\"audio.wav\""));
            let resp_body = r#"{"text":"帮我安装 Claude Code"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_body.len(),
                resp_body
            );
            let _ = s.write_all(resp.as_bytes());
        });

        let cfg = CloudAsrConfig {
            provider: "siliconflow".into(),
            url: format!("http://{addr}/v1/audio/transcriptions"),
            model: SILICONFLOW_ASR_MODEL.into(),
            api_key: secret.into(),
            language: "zh".into(),
        };
        let text = cloud_asr(&wav, &cfg, "小白泽").expect("cloud_asr succeeded");
        assert_eq!(text, "帮我安装 Claude Code");
        srv.join().unwrap();

        // 2. Negative: HTTP 401 returns Err AND scrubs secret from error message
        let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let srv2 = std::thread::spawn(move || {
            let (mut s, _) = listener2.accept().unwrap();
            let mut tmp = [0u8; 1024];
            let _ = s.read(&mut tmp);
            let body = r#"{"error":"invalid token sk-super-secret-do-not-leak"}"#;
            let resp = format!(
                "HTTP/1.1 401 Unauthorized\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = s.write_all(resp.as_bytes());
        });
        let cfg2 = CloudAsrConfig {
            url: format!("http://{addr2}/v1/audio/transcriptions"),
            ..cfg
        };
        let err = cloud_asr(&wav, &cfg2, "小白泽").unwrap_err();
        assert!(err.contains("http 401"), "unexpected err: {err}");
        assert!(!err.contains(secret), "secret leaked in error: {err}");
        srv2.join().unwrap();
    }

    #[test]
    fn proxied_asr_agent_caches_by_uri_and_rejects_invalid_proxy() {
        // Positive: first request builds and caches; identical URI reuses cached agent (hit=true)
        let (_a1, hit1) = cached_proxied_agent("socks5h://127.0.0.1:8800").expect("valid socks5h");
        assert!(!hit1, "first construction should populate cache");
        let (_a2, hit2) = cached_proxied_agent("socks5h://127.0.0.1:8800").expect("cache hit");
        assert!(hit2, "second call with same proxy URI must reuse cached agent");

        // Positive: changing URI replaces cache entry cleanly and subsequent call hits
        let (_a3, hit3) = cached_proxied_agent("http://127.0.0.1:8899").expect("valid http proxy");
        assert!(!hit3, "changed proxy URI must rebuild agent");
        let (_a4, hit4) = cached_proxied_agent("http://127.0.0.1:8899").expect("second hit");
        assert!(hit4);

        // Negative: malformed proxy URI returns None and does NOT clobber existing valid cache
        assert!(cached_proxied_agent(":::bad-proxy:::").is_none());
        let (_a5, hit5) = cached_proxied_agent("http://127.0.0.1:8899").expect("preserved cache");
        assert!(hit5, "invalid proxy attempt must not evict valid cached agent");
    }
}
