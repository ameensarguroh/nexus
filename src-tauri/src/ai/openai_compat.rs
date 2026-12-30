use reqwest::header::HeaderMap;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::sync::watch;

use crate::ai::gemini::{AiCallError, ChatMessage, ChatTurn, GenerationConfig, ToolCall, ToolFunctionCall};
use crate::ai::providers::RateLimitTracker;

#[derive(Debug, Deserialize)]
struct ModelsListResponse {
    #[serde(default)]
    data: Vec<ModelEntry>,
}

#[derive(Debug, Deserialize)]
struct ModelEntry {
    id: String,
}

#[derive(Debug, Deserialize)]
struct SseChunk {
    #[serde(default)]
    choices: Vec<SseChoice>,
    #[serde(default)]
    usage: Option<SseUsage>,
    #[serde(default)]
    error: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct SseChoice {
    #[serde(default)]
    delta: Option<SseDelta>,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SseDelta {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<SseToolCallDelta>>,
}

#[derive(Debug, Deserialize)]
struct SseToolCallDelta {
    #[serde(default)]
    index: usize,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    function: Option<SseFunctionDelta>,
}

#[derive(Debug, Deserialize)]
struct SseFunctionDelta {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    arguments: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SseUsage {
    #[serde(default)]
    prompt_tokens: Option<i64>,
    #[serde(default)]
    completion_tokens: Option<i64>,
}

#[derive(Default)]
struct PartialToolCall {
    #[allow(dead_code)]
    id: String,
    name: String,
    arguments_raw: String,
}

pub struct OpenAiCompatClient {
    http: reqwest::Client,
    provider: String,
    base_url: String,
    api_key: String,
}

impl OpenAiCompatClient {
    pub fn new(provider: &str, base_url: &str, api_key: &str) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| format!("Failed to build {provider} HTTP client: {e}"))?;

        Ok(Self {
            http,
            provider: provider.to_string(),
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: api_key.trim().to_string(),
        })
    }

    pub async fn list_models(&self) -> Result<Vec<String>, String> {
        if self.api_key.is_empty() {
            return Err(format!("{} API key not configured.", self.provider));
        }
        let url = format!("{}/models", self.base_url);
        let resp = tokio::time::timeout(
            Duration::from_secs(12),
            self.http
                .get(&url)
                .bearer_auth(&self.api_key)
                .send(),
        )
        .await
        .map_err(|_| format!("Timed out reaching {}.", self.provider))?
        .map_err(|e| format!("Unable to reach {}: {e}", self.provider))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format_http_error(&self.provider, status.as_u16(), &text));
        }

        let parsed: ModelsListResponse = resp
            .json()
            .await
            .map_err(|e| format!("Invalid /models response from {}: {e}", self.provider))?;

        let mut models: Vec<String> = parsed
            .data
            .into_iter()
            .map(|m| m.id)
            .filter(|id| is_chat_model(&self.provider, id))
            .collect();
        models.sort();
        models.dedup();
        Ok(models)
    }

    pub async fn chat_with_tools_stream_configured_detailed<F>(
        &self,
        model: &str,
        messages: &[ChatMessage],
        tools: Option<&[Value]>,
        cfg: GenerationConfig,
        rate_tracker: &RateLimitTracker,
        cancel_rx: &mut watch::Receiver<bool>,
        mut on_delta: F,
    ) -> Result<ChatTurn, AiCallError>
    where
        F: FnMut(&str),
    {
        if *cancel_rx.borrow() {
            return Err(AiCallError {
                message: "AI request was cancelled.".into(),
                prompt_tokens: None,
                completion_tokens: None,
                thinking_tokens: None,
                done_reason: None,
            });
        }

        let started_at = std::time::Instant::now();
        let url = format!("{}/chat/completions", self.base_url);
        let payload = build_payload(model, messages, tools, &cfg);

        let request_fut = self
            .http
            .post(&url)
            .bearer_auth(&self.api_key)
            .json(&payload)
            .send();

        let mut response = tokio::select! {
            _ = async {
                while !*cancel_rx.borrow() {
                    if cancel_rx.changed().await.is_err() {
                        break;
                    }
                }
            } => {
                return Err(AiCallError {
                    message: "AI request was cancelled.".into(),
                    prompt_tokens: None,
                    completion_tokens: None,
                    thinking_tokens: None,
                    done_reason: None,
                });
            }
            timed = tokio::time::timeout(Duration::from_secs(cfg.timeout_secs), request_fut) => {
                match timed {
                    Ok(Ok(r)) => r,
                    Ok(Err(e)) => {
                        return Err(AiCallError {
                            message: format!("Unable to reach {}: {e}", self.provider),
                            prompt_tokens: None,
                            completion_tokens: None,
                            thinking_tokens: None,
                            done_reason: None,
                        });
                    }
                    Err(_) => {
                        return Err(AiCallError {
                            message: format!("{} request timed out after {}s.", self.provider, cfg.timeout_secs),
                            prompt_tokens: None,
                            completion_tokens: None,
                            thinking_tokens: None,
                            done_reason: None,
                        });
                    }
                }
            }
        };

        capture_rate_limit_headers(&self.provider, response.headers(), rate_tracker);

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(AiCallError {
                message: format_http_error(&self.provider, status.as_u16(), &text),
                prompt_tokens: None,
                completion_tokens: None,
                thinking_tokens: None,
                done_reason: None,
            });
        }

        let mut line_buf = String::new();
        let mut raw_content = String::new();
        let mut partial_tools: BTreeMap<usize, PartialToolCall> = BTreeMap::new();
        let mut done_reason: Option<String> = None;
        let mut prompt_tokens: Option<i64> = None;
        let mut completion_tokens: Option<i64> = None;
        let mut ttft_ms: Option<i64> = None;

        loop {
            let chunk = tokio::select! {
                _ = async {
                    while !*cancel_rx.borrow() {
                        if cancel_rx.changed().await.is_err() {
                            break;
                        }
                    }
                } => {
                    return Err(AiCallError {
                        message: "AI request was cancelled.".into(),
                        prompt_tokens,
                        completion_tokens,
                        thinking_tokens: None,
                        done_reason,
                    });
                }
                next = tokio::time::timeout(Duration::from_secs(cfg.timeout_secs), response.chunk()) => {
                    match next {
                        Ok(Ok(Some(bytes))) => bytes,
                        Ok(Ok(None)) => break,
                        Ok(Err(e)) => {
                            return Err(AiCallError {
                                message: format!("Stream error from {}: {e}", self.provider),
                                prompt_tokens,
                                completion_tokens,
                                thinking_tokens: None,
                                done_reason,
                            });
                        }
                        Err(_) => {
                            return Err(AiCallError {
                                message: format!("{} stream timed out.", self.provider),
                                prompt_tokens,
                                completion_tokens,
                                thinking_tokens: None,
                                done_reason,
                            });
                        }
                    }
                }
            };

            line_buf.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(newline_pos) = line_buf.find('\n') {
                let line = line_buf[..newline_pos].trim().to_string();
                line_buf.drain(..=newline_pos);
                if !line.starts_with("data:") {
                    continue;
                }
                let data = line.trim_start_matches("data:").trim();
                if data.is_empty() || data == "[DONE]" {
                    continue;
                }
                if let Ok(parsed) = serde_json::from_str::<SseChunk>(data) {
                    if let Some(err) = parsed.error {
                        return Err(AiCallError {
                            message: format!("{} error: {}", self.provider, err),
                            prompt_tokens,
                            completion_tokens,
                            thinking_tokens: None,
                            done_reason,
                        });
                    }
                    if let Some(usage) = parsed.usage {
                        if usage.prompt_tokens.is_some() {
                            prompt_tokens = usage.prompt_tokens;
                        }
                        if usage.completion_tokens.is_some() {
                            completion_tokens = usage.completion_tokens;
                        }
                    }
                    if let Some(choice) = parsed.choices.into_iter().next() {
                        if choice.finish_reason.is_some() {
                            done_reason = choice.finish_reason;
                        }
                        if let Some(delta) = choice.delta {
                            if let Some(text) = delta.content {
                                if !text.is_empty() {
                                    if ttft_ms.is_none() {
                                        ttft_ms = Some(started_at.elapsed().as_millis() as i64);
                                    }
                                    raw_content.push_str(&text);
                                    on_delta(&text);
                                }
                            }
                            if let Some(tcs) = delta.tool_calls {
                                for tc in tcs {
                                    let entry = partial_tools.entry(tc.index).or_default();
                                    if let Some(id) = tc.id {
                                        entry.id = id;
                                    }
                                    if let Some(f) = tc.function {
                                        if let Some(n) = f.name {
                                            entry.name.push_str(&n);
                                        }
                                        if let Some(a) = f.arguments {
                                            entry.arguments_raw.push_str(&a);
                                        }
                                    }
                                }
                                if ttft_ms.is_none() {
                                    ttft_ms = Some(started_at.elapsed().as_millis() as i64);
                                }
                            }
                        }
                    }
                }
            }
        }

        let tool_calls: Vec<ToolCall> = partial_tools
            .into_values()
            .filter(|pt| !pt.name.trim().is_empty())
            .map(|pt| {
                let args = serde_json::from_str::<Value>(&pt.arguments_raw)
                    .unwrap_or_else(|_| json!({}));
                ToolCall {
                    function: ToolFunctionCall {
                        name: pt.name,
                        arguments: args,
                    },
                    thought_signature: None,
                }
            })
            .collect();

        let clean_content = raw_content.trim().to_string();
        if clean_content.is_empty() && tool_calls.is_empty() {
            return Err(AiCallError {
                message: format!(
                    "{} completed without returning any content or tool calls.",
                    self.provider
                ),
                prompt_tokens,
                completion_tokens,
                thinking_tokens: None,
                done_reason,
            });
        }

        Ok(ChatTurn {
            content: clean_content,
            tool_calls,
            prompt_tokens,
            completion_tokens,
            thinking_tokens: None,
            ttft_ms,
        })
    }
}

fn capture_rate_limit_headers(provider: &str, headers: &HeaderMap, tracker: &RateLimitTracker) {
    let get_i64 = |name: &str| -> Option<i64> {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<i64>().ok())
    };
    let get_str = |name: &str| -> Option<String> {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };

    tracker.record_headers(
        provider,
        get_i64("x-ratelimit-limit-requests"),
        get_i64("x-ratelimit-remaining-requests"),
        get_str("x-ratelimit-reset-requests"),
        get_i64("x-ratelimit-limit-tokens"),
        get_i64("x-ratelimit-remaining-tokens"),
        get_str("x-ratelimit-reset-tokens"),
    );
}

fn build_payload(
    model: &str,
    messages: &[ChatMessage],
    tools: Option<&[Value]>,
    cfg: &GenerationConfig,
) -> Value {
    let mut oai_messages: Vec<Value> = Vec::new();
    for (idx, msg) in messages.iter().enumerate() {
        match msg.role.as_str() {
            "system" | "user" => {
                oai_messages.push(json!({
                    "role": msg.role,
                    "content": msg.content
                }));
            }
            "assistant" | "model" => {
                let mut m = json!({
                    "role": "assistant",
                    "content": msg.content
                });
                if let Some(ref tcs) = msg.tool_calls {
                    if !tcs.is_empty() {
                        let calls: Vec<Value> = tcs
                            .iter()
                            .enumerate()
                            .map(|(i, tc)| {
                                json!({
                                    "id": format!("call_{}_{}", idx, i),
                                    "type": "function",
                                    "function": {
                                        "name": tc.function.name,
                                        "arguments": serde_json::to_string(&tc.function.arguments).unwrap_or_else(|_| "{}".into())
                                    }
                                })
                            })
                            .collect();
                        m["tool_calls"] = Value::Array(calls);
                    }
                }
                oai_messages.push(m);
            }
            "tool" => {
                oai_messages.push(json!({
                    "role": "tool",
                    "tool_call_id": format!("call_{}_0", idx.saturating_sub(1)),
                    "name": msg.tool_name.clone().unwrap_or_else(|| "tool".into()),
                    "content": msg.content
                }));
            }
            _ => {}
        }
    }

    let mut body = json!({
        "model": model,
        "messages": oai_messages,
        "temperature": cfg.temperature,
        "max_tokens": cfg.num_predict.max(256),
        "stream": true,
        "stream_options": { "include_usage": true }
    });

    if let Some(tool_list) = tools {
        if !tool_list.is_empty() {
            body["tools"] = Value::Array(tool_list.to_vec());
        }
    }

    body
}

fn is_chat_model(provider: &str, id: &str) -> bool {
    let lower = id.to_lowercase();
    let excluded = [
        "whisper",
        "tts",
        "embed",
        "dall-e",
        "moderation",
        "guard",
        "audio",
        "realtime",
        "sora",
        "babbage",
        "davinci",
    ];
    if excluded.iter().any(|p| lower.contains(p)) {
        return false;
    }
    if provider == "openai" {
        return lower.starts_with("gpt-")
            || lower.starts_with("o1")
            || lower.starts_with("o3")
            || lower.starts_with("o4");
    }
    true
}

fn format_http_error(provider: &str, status: u16, body: &str) -> String {
    let parsed_msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| body.chars().take(240).collect());

    match status {
        401 | 403 => format!("{provider} API key rejected ({status}): {parsed_msg}"),
        404 => format!("{provider} model not found ({status}): {parsed_msg}"),
        429 => format!("{provider} rate limit exceeded (429): {parsed_msg}"),
        _ => format!("{provider} returned HTTP {status}: {parsed_msg}"),
    }
}
