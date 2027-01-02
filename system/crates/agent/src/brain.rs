//! OpenAI Chat Completions SSE client for `aginxbrain`.
//!
//! Enforces two source-level invariants from NATIVE-AGENT.md:
//! 1. Byte-line buffering before UTF-8 decoding (never split multi-byte CJK across TCP chunks).
//! 2. Dual incremental / full-prefix-resend accumulation for `tool_calls[].function.arguments`.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DEFAULT_BRAIN_URL: &str = "https://brain.aginx.net";
pub const DEFAULT_MODEL_TAG: &str = "opus";

fn env_non_empty(keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Ok(v) = std::env::var(k) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// True when `base_url` points strictly to the first-party `brain.aginx.net` gateway host
/// (rejecting spoofed subdomains like `brain.aginx.net.evil.com` or query-string tricks).
pub fn is_aginxbrain_url(base_url: &str) -> bool {
    let trimmed = base_url.trim().to_ascii_lowercase();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed.as_str());
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = host_port.split(':').next().unwrap_or("");
    host == "brain.aginx.net"
}

/// True when `base_url` targets localhost or a private LAN host (e.g. Ollama / vLLM),
/// where an API key is commonly omitted.
pub fn is_local_endpoint(base_url: &str) -> bool {
    let stripped = base_url
        .trim()
        .to_ascii_lowercase()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .to_string();
    let host_port = stripped.split('/').next().unwrap_or("");
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host.starts_with("192.168.")
        || host.starts_with("10.")
        || host.ends_with(".local")
        || host.starts_with("172.")
            && host
                .split('.')
                .nth(1)
                .and_then(|s| s.parse::<u8>().ok())
                .is_some_and(|n| (16..=31).contains(&n))
}

/// Build the OpenAI-compatible Chat Completions endpoint without duplicating `/v1`.
///
/// Examples:
/// - `https://brain.aginx.net` -> `https://brain.aginx.net/v1/chat/completions`
/// - `https://api.deepseek.com/v1` -> `https://api.deepseek.com/v1/chat/completions`
/// - `https://api.siliconflow.cn/v1/` -> `https://api.siliconflow.cn/v1/chat/completions`
/// - `https://open.bigmodel.cn/api/paas/v4` -> `https://open.bigmodel.cn/api/paas/v4/chat/completions`
/// - `https://host/v1/chat/completions` -> unchanged
pub fn completions_url(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if base.ends_with("/chat/completions") {
        return base.to_string();
    }
    let last_seg = base.rsplit('/').next().unwrap_or("");
    let is_version_seg = last_seg.len() >= 2
        && last_seg.starts_with('v')
        && last_seg[1..].bytes().all(|b| b.is_ascii_digit());
    if is_version_seg {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    }
}

#[derive(Debug, Clone)]
pub struct BrainConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub connect_timeout: Duration,
    pub first_token_timeout: Duration,
    pub frame_timeout: Duration,
}

impl BrainConfig {
    pub fn from_env() -> Self {
        // Priority: explicit BYOK `BAIZE_LLM_*` -> legacy `AGINXBRAIN_*` -> standard `OPENAI_*`.
        let base_url = env_non_empty(&["BAIZE_LLM_URL", "AGINXBRAIN_URL", "OPENAI_BASE_URL"])
            .unwrap_or_else(|| DEFAULT_BRAIN_URL.to_string());
        let is_first_party = is_aginxbrain_url(&base_url);
        let api_key = env_non_empty(&["BAIZE_LLM_API_KEY"])
            .or_else(|| {
                if is_first_party {
                    fetch_brain_key_from_secretd()
                } else {
                    None
                }
            })
            .or_else(|| {
                if is_first_party {
                    env_non_empty(&["AGINXBRAIN_API_KEY", "OPENAI_API_KEY"])
                } else {
                    env_non_empty(&["OPENAI_API_KEY", "AGINXBRAIN_API_KEY"])
                }
            })
            .unwrap_or_default();
        let model = env_non_empty(&["BAIZE_LLM_MODEL", "AGINXBRAIN_MODEL", "OPENAI_MODEL"])
            .unwrap_or_else(|| DEFAULT_MODEL_TAG.to_string());
        Self {
            base_url,
            api_key,
            model,
            connect_timeout: Duration::from_secs(15),
            // Reasoning models can take 20-35s before first token on tool chains.
            first_token_timeout: Duration::from_secs(45),
            frame_timeout: Duration::from_secs(45),
        }
    }

    pub fn is_aginxbrain(&self) -> bool {
        is_aginxbrain_url(&self.base_url)
    }

    pub fn fast_model_from_env() -> Option<String> {
        env_non_empty(&["BAIZE_FAST_MODEL", "AGINXBRAIN_FAST_MODEL"])
    }
}

/// Request `AGINXBRAIN_API_KEY` from local `aginx-secretd` (`brain.primary` scope).
/// Silently returns `None` when `aginx-secretd` is absent (e.g. dev hosts / tests).
fn fetch_brain_key_from_secretd() -> Option<String> {
    let sock = aginx_secret::client::default_socket();
    if !sock.exists() {
        return None;
    }
    let resp = aginx_secret::client::request(
        &sock,
        &serde_json::json!({"op": "env", "name": "AGINXBRAIN_API_KEY"}),
    )
    .ok()?;
    if !resp.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        return None;
    }
    resp.pointer("/data/value")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub function: ToolCallFunction,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolCallFunction {
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Usage {
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
    #[serde(default)]
    pub total_tokens: u64,
}

#[derive(Debug, Clone)]
pub struct ChatResponse {
    pub content: String,
    pub reasoning_content: Option<String>,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: Option<String>,
    pub usage: Option<Usage>,
}

#[derive(Debug, Default)]
struct ToolCallSlot {
    id: String,
    kind: String,
    name: String,
    arguments: String,
}

/// Stateful SSE line-to-response accumulator.
/// Separated from HTTP transport so chunk-splitting & prefix-resend are unit-testable.
#[derive(Debug, Default)]
pub struct SseAccumulator {
    raw_buf: Vec<u8>,
    content: String,
    reasoning: String,
    tool_slots: BTreeMap<usize, ToolCallSlot>,
    finish_reason: Option<String>,
    usage: Option<Usage>,
    done: bool,
}

impl SseAccumulator {
    /// Feed raw TCP bytes. Calls `on_chunk` for each decoded text delta.
    pub fn push_bytes<F>(&mut self, bytes: &[u8], mut on_chunk: F) -> Result<()>
    where
        F: FnMut(&str),
    {
        self.raw_buf.extend_from_slice(bytes);
        while let Some(pos) = self.raw_buf.iter().position(|&b| b == b'\n') {
            let mut line_bytes: Vec<u8> = self.raw_buf.drain(..=pos).collect();
            if line_bytes.last() == Some(&b'\n') {
                line_bytes.pop();
            }
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8(line_bytes)
                .context("SSE line contained invalid UTF-8")?;
            self.process_line(&line, &mut on_chunk)?;
        }
        Ok(())
    }

    /// Flush any trailing line without newline at EOF.
    pub fn finish<F>(&mut self, mut on_chunk: F) -> Result<ChatResponse>
    where
        F: FnMut(&str),
    {
        if !self.raw_buf.is_empty() {
            let mut rest = std::mem::take(&mut self.raw_buf);
            if rest.last() == Some(&b'\r') {
                rest.pop();
            }
            let line = String::from_utf8(rest).context("SSE trailing line invalid UTF-8")?;
            self.process_line(&line, &mut on_chunk)?;
        }

        let tool_calls = self
            .tool_slots
            .values()
            .filter(|s| !s.name.is_empty())
            .enumerate()
            .map(|(idx, s)| ToolCall {
                id: if s.id.is_empty() {
                    format!("call_{idx}")
                } else {
                    s.id.clone()
                },
                kind: if s.kind.is_empty() {
                    "function".to_string()
                } else {
                    s.kind.clone()
                },
                function: ToolCallFunction {
                    name: s.name.clone(),
                    arguments: if s.arguments.is_empty() {
                        "{}".to_string()
                    } else {
                        s.arguments.clone()
                    },
                },
            })
            .collect();

        Ok(ChatResponse {
            content: std::mem::take(&mut self.content),
            reasoning_content: if self.reasoning.is_empty() {
                None
            } else {
                Some(std::mem::take(&mut self.reasoning))
            },
            tool_calls,
            finish_reason: self.finish_reason.take(),
            usage: self.usage.take(),
        })
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    fn process_line<F>(&mut self, line: &str, on_chunk: &mut F) -> Result<()>
    where
        F: FnMut(&str),
    {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(':') {
            return Ok(());
        }
        let Some(data) = trimmed.strip_prefix("data:") else {
            return Ok(());
        };
        let data = data.trim();
        if data == "[DONE]" {
            self.done = true;
            return Ok(());
        }
        let v: Value = serde_json::from_str(data)
            .with_context(|| format!("invalid SSE JSON chunk: {data}"))?;

        if let Some(u) = v.get("usage").filter(|u| !u.is_null())
            && let Ok(parsed) = serde_json::from_value::<Usage>(u.clone()) {
                self.usage = Some(parsed);
            }

        if let Some(choices) = v.get("choices").and_then(|c| c.as_array())
            && let Some(c0) = choices.first() {
                if let Some(fr) = c0.get("finish_reason").and_then(|x| x.as_str()) {
                    self.finish_reason = Some(fr.to_string());
                }
                if let Some(delta) = c0.get("delta") {
                    if let Some(rc) = delta.get("reasoning_content").and_then(|x| x.as_str()) {
                        self.reasoning.push_str(rc);
                    }
                    if let Some(text) = delta.get("content").and_then(|x| x.as_str())
                        && !text.is_empty() {
                            self.content.push_str(text);
                            on_chunk(text);
                        }
                    if let Some(tcs) = delta.get("tool_calls").and_then(|x| x.as_array()) {
                        for tc in tcs {
                            let idx = tc.get("index").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                            let slot = self.tool_slots.entry(idx).or_default();
                            if let Some(id) = tc.get("id").and_then(|x| x.as_str())
                                && !id.is_empty() {
                                    slot.id = id.to_string();
                                }
                            if let Some(kind) = tc.get("type").and_then(|x| x.as_str())
                                && !kind.is_empty() {
                                    slot.kind = kind.to_string();
                                }
                            if let Some(func) = tc.get("function") {
                                if let Some(name) = func.get("name").and_then(|x| x.as_str())
                                    && !name.is_empty() {
                                        if slot.name.is_empty() || name.starts_with(&slot.name) {
                                            slot.name = name.to_string();
                                        } else {
                                            slot.name.push_str(name);
                                        }
                                    }
                                if let Some(args_delta) =
                                    func.get("arguments").and_then(|x| x.as_str())
                                    && !args_delta.is_empty() {
                                        if !slot.arguments.is_empty()
                                            && args_delta.starts_with(&slot.arguments)
                                        {
                                            // Full-prefix resend compatibility
                                            slot.arguments = args_delta.to_string();
                                        } else {
                                            slot.arguments.push_str(args_delta);
                                        }
                                    }
                            }
                        }
                    }
                }
            }
        Ok(())
    }
}

/// Walk the full `std::error::Error::source()` chain so transport failures
/// surface the real root cause (DNS, reset, TLS, unreachable) instead of
/// stopping at `error sending request for url (...)`.
pub fn format_error_chain(err: &(dyn std::error::Error + 'static)) -> String {
    let mut out = err.to_string();
    let mut cur = err.source();
    while let Some(src) = cur {
        out.push_str(" -> ");
        out.push_str(&src.to_string());
        cur = src.source();
    }
    out
}

fn resolve_llm_proxy_url(base_url: &str) -> Option<String> {
    if std::env::var("BAIZE_PROXY_FOR_LLM")
        .ok()
        .is_some_and(|v| matches!(v.trim(), "0" | "false" | "off" | "no"))
    {
        return None;
    }
    let proxy = env_non_empty(&[
        "BAIZE_PROXY_URL",
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ])?;
    if baize_common::should_bypass_lan_proxy(&proxy) {
        return None;
    }
    let no_proxy = env_non_empty(&["BAIZE_NO_PROXY", "NO_PROXY", "no_proxy"])
        .unwrap_or_else(|| baize_common::DEFAULT_NO_PROXY.to_string());
    if baize_common::host_matches_no_proxy(base_url, &no_proxy) {
        return None;
    }
    Some(proxy)
}

fn build_http_client_with_proxy(
    cfg: &BrainConfig,
    proxy_url: Option<&str>,
) -> Result<reqwest::Client> {
    // Match crates/channels mobile hardening: HTTP/1.1 + short idle pool so Wi-Fi AP drops
    // shed half-open sockets quickly. Honor explicit BAIZE_PROXY_URL / HTTPS_PROXY for
    // overseas endpoints (OpenAI / OpenRouter / Groq) while bypassing domestic/LAN hosts via NO_PROXY.
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .http1_only()
        .pool_max_idle_per_host(1)
        .pool_idle_timeout(Duration::from_secs(20))
        .tcp_nodelay(true)
        .connect_timeout(cfg.connect_timeout);
    if let Some(url) = proxy_url {
        let proxy = reqwest::Proxy::all(url)
            .with_context(|| format!("invalid LLM proxy URL: {url}"))?;
        builder = builder.proxy(proxy);
    }
    builder.build().context("failed to build reqwest client")
}

#[derive(Clone)]
pub struct BrainClient {
    config: BrainConfig,
    http: Arc<RwLock<(Option<String>, reqwest::Client)>>,
}

impl BrainClient {
    pub fn new(config: BrainConfig) -> Result<Self> {
        let proxy_url = resolve_llm_proxy_url(&config.base_url);
        let http = build_http_client_with_proxy(&config, proxy_url.as_deref())?;
        Ok(Self {
            config,
            http: Arc::new(RwLock::new((proxy_url, http))),
        })
    }

    pub fn config(&self) -> &BrainConfig {
        &self.config
    }

    fn current_http(&self) -> reqwest::Client {
        let want_proxy = resolve_llm_proxy_url(&self.config.base_url);
        {
            let guard = self.http.read().expect("http client lock poisoned");
            if guard.0 == want_proxy {
                return guard.1.clone();
            }
        }
        // Network route changed (e.g. Wi-Fi off -> pure 4G bypassing LAN proxy, or Wi-Fi back):
        // hot-swap the HTTP client transparently with zero daemon restart.
        if let Ok(fresh) = build_http_client_with_proxy(&self.config, want_proxy.as_deref())
            && let Ok(mut guard) = self.http.write()
        {
            *guard = (want_proxy, fresh.clone());
            return fresh;
        }
        self.http
            .read()
            .expect("http client lock poisoned")
            .1
            .clone()
    }

    /// Replace the pooled HTTP client with a fresh instance to discard
    /// stale/half-open TCP sockets after a Wi-Fi or upstream hiccup.
    pub fn refresh_http(&self) {
        let proxy_url = resolve_llm_proxy_url(&self.config.base_url);
        if let Ok(fresh) = build_http_client_with_proxy(&self.config, proxy_url.as_deref())
            && let Ok(mut guard) = self.http.write()
        {
            *guard = (proxy_url, fresh);
        }
    }

    /// Stream a chat completion from `aginxbrain`.
    /// Retries up to 2 times (3 attempts total) with a fresh HTTP client pool
    /// and brief backoff on transport/timeout/5xx errors before any token arrives.
    pub async fn stream_chat<F>(
        &self,
        messages: &[Value],
        tools: &[Value],
        model_override: Option<&str>,
        mut on_chunk: F,
    ) -> Result<ChatResponse>
    where
        F: FnMut(&str),
    {
        const BACKOFF_MS: [u64; 2] = [500, 1500];
        for (attempt, &delay_ms) in BACKOFF_MS.iter().enumerate() {
            match self
                .stream_chat_once(messages, tools, model_override, &mut on_chunk)
                .await
            {
                Ok(resp) => return Ok(resp),
                Err(AttemptError::Retryable(e)) => {
                    tracing::warn!(
                        "brain transport/timeout error on attempt {}, refreshing http client & retrying in {}ms: {e}",
                        attempt + 1,
                        delay_ms
                    );
                    self.refresh_http();
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                }
                Err(AttemptError::Fatal(e)) => return Err(e),
            }
        }
        self.stream_chat_once(messages, tools, model_override, &mut on_chunk)
            .await
            .map_err(|e| match e {
                AttemptError::Retryable(err) | AttemptError::Fatal(err) => err,
            })
    }

    async fn stream_chat_once<F>(
        &self,
        messages: &[Value],
        tools: &[Value],
        model_override: Option<&str>,
        on_chunk: &mut F,
    ) -> std::result::Result<ChatResponse, AttemptError>
    where
        F: FnMut(&str),
    {
        if self.config.api_key.is_empty() && !is_local_endpoint(&self.config.base_url) {
            return Err(AttemptError::Fatal(anyhow!(
                "尚未配置大模型 API Key：请打开桌面「设置 → 大模型」填入 DeepSeek / 硅基流动 / 通义千问 / OpenRouter / OpenAI 或本地 Ollama，或在 /etc/aginx/env 中设置 OPENAI_BASE_URL、OPENAI_API_KEY、OPENAI_MODEL 后重启 aginx-agent"
            )));
        }
        let url = completions_url(&self.config.base_url);
        let model = model_override.unwrap_or(&self.config.model);

        let mut body = serde_json::json!({
            "model": model,
            "messages": messages,
            "stream": true,
            "stream_options": { "include_usage": true }
        });
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools.to_vec());
        }

        let http = self.current_http();
        let mut req = http.post(&url).json(&body);
        if !self.config.api_key.is_empty() {
            req = req.bearer_auth(&self.config.api_key);
        }

        let resp = tokio::time::timeout(self.config.first_token_timeout, req.send())
            .await
            .map_err(|_| {
                AttemptError::Retryable(anyhow!("first-token timeout waiting for HTTP headers"))
            })?
            .map_err(|e| {
                AttemptError::Retryable(anyhow!("HTTP request failed: {}", format_error_chain(&e)))
            })?;

        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            let err = anyhow!("aginxbrain returned HTTP {status}: {text}");
            if status.is_server_error() || status.as_u16() == 429 {
                return Err(AttemptError::Retryable(err));
            }
            return Err(AttemptError::Fatal(err));
        }

        let mut stream = resp.bytes_stream();
        let mut acc = SseAccumulator::default();
        let mut got_first = false;

        loop {
            let timeout = if got_first {
                self.config.frame_timeout
            } else {
                self.config.first_token_timeout
            };
            let next = tokio::time::timeout(timeout, stream.next()).await;
            match next {
                Err(_) => {
                    if !got_first {
                        return Err(AttemptError::Retryable(anyhow!(
                            "first-token timeout waiting for SSE body"
                        )));
                    }
                    return Err(AttemptError::Fatal(anyhow!(
                        "inter-frame timeout waiting for SSE chunk"
                    )));
                }
                Ok(None) => break,
                Ok(Some(Err(e))) => {
                    let err = anyhow!("SSE stream read error: {}", format_error_chain(&e));
                    if !got_first {
                        return Err(AttemptError::Retryable(err));
                    }
                    return Err(AttemptError::Fatal(err));
                }
                Ok(Some(Ok(chunk))) => {
                    got_first = true;
                    acc.push_bytes(&chunk, |s| on_chunk(s))
                        .map_err(AttemptError::Fatal)?;
                    if acc.is_done() {
                        break;
                    }
                }
            }
        }

        acc.finish(|s| on_chunk(s)).map_err(AttemptError::Fatal)
    }
}

enum AttemptError {
    Retryable(anyhow::Error),
    Fatal(anyhow::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completions_url_avoids_duplicate_v1_and_handles_v4() {
        assert_eq!(
            completions_url("https://brain.aginx.net"),
            "https://brain.aginx.net/v1/chat/completions"
        );
        assert_eq!(
            completions_url("https://api.deepseek.com/v1"),
            "https://api.deepseek.com/v1/chat/completions"
        );
        assert_eq!(
            completions_url("https://api.siliconflow.cn/v1/"),
            "https://api.siliconflow.cn/v1/chat/completions"
        );
        assert_eq!(
            completions_url("https://dashscope.aliyuncs.com/compatible-mode/v1"),
            "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions"
        );
        assert_eq!(
            completions_url("https://open.bigmodel.cn/api/paas/v4"),
            "https://open.bigmodel.cn/api/paas/v4/chat/completions"
        );
        assert_eq!(
            completions_url("https://openrouter.ai/api/v1/chat/completions"),
            "https://openrouter.ai/api/v1/chat/completions"
        );
        assert_eq!(
            completions_url("http://192.168.1.10:11434/v1"),
            "http://192.168.1.10:11434/v1/chat/completions"
        );
    }

    #[test]
    fn endpoint_classification_distinguishes_aginxbrain_cloud_and_local() {
        assert!(is_aginxbrain_url("https://brain.aginx.net"));
        assert!(is_aginxbrain_url("https://brain.aginx.net/v1"));
        assert!(!is_aginxbrain_url("https://api.deepseek.com/v1"));

        assert!(is_local_endpoint("http://127.0.0.1:11434/v1"));
        assert!(is_local_endpoint("http://localhost:8000/v1"));
        assert!(is_local_endpoint("http://192.168.1.20:11434/v1"));
        assert!(is_local_endpoint("http://10.0.0.5:11434/v1"));
        assert!(!is_local_endpoint("https://api.deepseek.com/v1"));
        assert!(!is_local_endpoint("https://brain.aginx.net"));
    }

    #[tokio::test]
    async fn missing_api_key_fails_fast_for_cloud_with_onboarding_message() {
        let client = BrainClient::new(BrainConfig {
            base_url: "https://api.deepseek.com/v1".into(),
            api_key: String::new(),
            model: "deepseek-chat".into(),
            connect_timeout: Duration::from_secs(2),
            first_token_timeout: Duration::from_secs(2),
            frame_timeout: Duration::from_secs(2),
        })
        .unwrap();
        let err = client
            .stream_chat(&[serde_json::json!({"role":"user","content":"hi"})], &[], None, |_| {})
            .await
            .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("尚未配置大模型 API Key"), "got: {msg}");
        assert!(msg.contains("设置"), "got: {msg}");
    }
}
