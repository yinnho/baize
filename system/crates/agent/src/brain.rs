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
        let base_url = std::env::var("AGINXBRAIN_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_BRAIN_URL.to_string());
        // On-device first: ask aginx-secretd UDS (never exposes key in env);
        // fall back to host env var AGINXBRAIN_API_KEY for local dev.
        let api_key = fetch_brain_key_from_secretd()
            .or_else(|| {
                std::env::var("AGINXBRAIN_API_KEY")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_default();
        let model = std::env::var("AGINXBRAIN_MODEL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_MODEL_TAG.to_string());
        Self {
            base_url,
            api_key,
            model,
            connect_timeout: Duration::from_secs(15),
            // Reasoning models behind aginxbrain can take 20-35s before first token on tool chains.
            first_token_timeout: Duration::from_secs(45),
            frame_timeout: Duration::from_secs(45),
        }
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

        if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
            if let Ok(parsed) = serde_json::from_value::<Usage>(u.clone()) {
                self.usage = Some(parsed);
            }
        }

        if let Some(choices) = v.get("choices").and_then(|c| c.as_array()) {
            if let Some(c0) = choices.first() {
                if let Some(fr) = c0.get("finish_reason").and_then(|x| x.as_str()) {
                    self.finish_reason = Some(fr.to_string());
                }
                if let Some(delta) = c0.get("delta") {
                    if let Some(rc) = delta.get("reasoning_content").and_then(|x| x.as_str()) {
                        self.reasoning.push_str(rc);
                    }
                    if let Some(text) = delta.get("content").and_then(|x| x.as_str()) {
                        if !text.is_empty() {
                            self.content.push_str(text);
                            on_chunk(text);
                        }
                    }
                    if let Some(tcs) = delta.get("tool_calls").and_then(|x| x.as_array()) {
                        for tc in tcs {
                            let idx = tc.get("index").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                            let slot = self.tool_slots.entry(idx).or_default();
                            if let Some(id) = tc.get("id").and_then(|x| x.as_str()) {
                                if !id.is_empty() {
                                    slot.id = id.to_string();
                                }
                            }
                            if let Some(kind) = tc.get("type").and_then(|x| x.as_str()) {
                                if !kind.is_empty() {
                                    slot.kind = kind.to_string();
                                }
                            }
                            if let Some(func) = tc.get("function") {
                                if let Some(name) = func.get("name").and_then(|x| x.as_str()) {
                                    if !name.is_empty() {
                                        if slot.name.is_empty() || name.starts_with(&slot.name) {
                                            slot.name = name.to_string();
                                        } else {
                                            slot.name.push_str(name);
                                        }
                                    }
                                }
                                if let Some(args_delta) =
                                    func.get("arguments").and_then(|x| x.as_str())
                                {
                                    if !args_delta.is_empty() {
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

fn build_http_client(cfg: &BrainConfig) -> Result<reqwest::Client> {
    // Match crates/channels mobile hardening: HTTP/1.1 + no ambient proxy +
    // short idle pool so Wi-Fi AP drops shed half-open sockets quickly.
    reqwest::Client::builder()
        .no_proxy()
        .http1_only()
        .pool_max_idle_per_host(1)
        .pool_idle_timeout(Duration::from_secs(20))
        .tcp_nodelay(true)
        .connect_timeout(cfg.connect_timeout)
        .build()
        .context("failed to build reqwest client")
}

#[derive(Clone)]
pub struct BrainClient {
    config: BrainConfig,
    http: Arc<RwLock<reqwest::Client>>,
}

impl BrainClient {
    pub fn new(config: BrainConfig) -> Result<Self> {
        let http = build_http_client(&config)?;
        Ok(Self {
            config,
            http: Arc::new(RwLock::new(http)),
        })
    }

    pub fn config(&self) -> &BrainConfig {
        &self.config
    }

    fn current_http(&self) -> reqwest::Client {
        self.http
            .read()
            .expect("http client lock poisoned")
            .clone()
    }

    /// Replace the pooled HTTP client with a fresh instance to discard
    /// stale/half-open TCP sockets after a Wi-Fi or upstream hiccup.
    pub fn refresh_http(&self) {
        if let Ok(fresh) = build_http_client(&self.config) {
            if let Ok(mut guard) = self.http.write() {
                *guard = fresh;
            }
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
        let mut last_err = None;
        for attempt in 0..=BACKOFF_MS.len() {
            match self
                .stream_chat_once(messages, tools, model_override, &mut on_chunk)
                .await
            {
                Ok(resp) => return Ok(resp),
                Err(AttemptError::Retryable(e)) if attempt < BACKOFF_MS.len() => {
                    tracing::warn!(
                        "brain transport/timeout error on attempt {}, refreshing http client & retrying in {}ms: {e}",
                        attempt + 1,
                        BACKOFF_MS[attempt]
                    );
                    self.refresh_http();
                    tokio::time::sleep(Duration::from_millis(BACKOFF_MS[attempt])).await;
                    last_err = Some(e);
                    continue;
                }
                Err(AttemptError::Retryable(e)) | Err(AttemptError::Fatal(e)) => return Err(e),
            }
        }
        Err(last_err.unwrap_or_else(|| anyhow!("stream_chat failed")))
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
        let url = format!(
            "{}/v1/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );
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
