//! OpenAI Chat Completions SSE client for `aginxbrain`.
//!
//! Enforces two source-level invariants from NATIVE-AGENT.md:
//! 1. Byte-line buffering before UTF-8 decoding (never split multi-byte CJK across TCP chunks).
//! 2. Dual incremental / full-prefix-resend accumulation for `tool_calls[].function.arguments`.

use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DEFAULT_BRAIN_URL: &str = "https://brain.aginx.net";
pub const DEFAULT_MODEL_TAG: &str = "auto";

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
            connect_timeout: Duration::from_secs(10),
            first_token_timeout: Duration::from_secs(20),
            frame_timeout: Duration::from_secs(30),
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

#[derive(Clone)]
pub struct BrainClient {
    config: BrainConfig,
    http: reqwest::Client,
}

impl BrainClient {
    pub fn new(config: BrainConfig) -> Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(config.connect_timeout)
            .build()
            .context("failed to build reqwest client")?;
        Ok(Self { config, http })
    }

    pub fn config(&self) -> &BrainConfig {
        &self.config
    }

    /// Stream a chat completion from `aginxbrain`.
    /// Retries once automatically if the first token times out (guards against upstream stalls).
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
        let mut last_err = None;
        for attempt in 0..2 {
            match self
                .stream_chat_once(messages, tools, model_override, &mut on_chunk)
                .await
            {
                Ok(resp) => return Ok(resp),
                Err(FirstTokenTimeout(e)) if attempt == 0 => {
                    tracing::warn!("first-token timeout on attempt 1, retrying: {e}");
                    last_err = Some(e);
                    continue;
                }
                Err(FirstTokenTimeout(e)) => return Err(e),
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
    ) -> std::result::Result<ChatResponse, FirstTokenTimeout>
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

        let mut req = self.http.post(&url).json(&body);
        if !self.config.api_key.is_empty() {
            req = req.bearer_auth(&self.config.api_key);
        }

        let resp = tokio::time::timeout(self.config.first_token_timeout, req.send())
            .await
            .map_err(|_| FirstTokenTimeout(anyhow!("first-token timeout waiting for HTTP headers")))?
            .map_err(|e| FirstTokenTimeout(anyhow!("HTTP request failed: {e}")))?;

        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(FirstTokenTimeout(anyhow!(
                "aginxbrain returned HTTP {status}: {text}"
            )));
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
                        return Err(FirstTokenTimeout(anyhow!(
                            "first-token timeout waiting for SSE body"
                        )));
                    }
                    return Err(FirstTokenTimeout(anyhow!(
                        "inter-frame timeout waiting for SSE chunk"
                    )));
                }
                Ok(None) => break,
                Ok(Some(Err(e))) => {
                    return Err(FirstTokenTimeout(anyhow!("SSE stream read error: {e}")));
                }
                Ok(Some(Ok(chunk))) => {
                    got_first = true;
                    acc.push_bytes(&chunk, |s| on_chunk(s))
                        .map_err(FirstTokenTimeout)?;
                    if acc.is_done() {
                        break;
                    }
                }
            }
        }

        acc.finish(|s| on_chunk(s)).map_err(FirstTokenTimeout)
    }
}

struct FirstTokenTimeout(anyhow::Error);
