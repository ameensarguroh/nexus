use keyring::Entry;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::time::Duration;
use tokio::sync::watch;

use crate::models::{AiConfig, AiHealth};

pub const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";
const KEYRING_SERVICE: &str = "nexus-desktop";
const KEYRING_USER: &str = "gemini-api-key-v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolFunctionCall {
    pub name: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub function: ToolFunctionCall,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thought_signature: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GenerationConfig {
    pub num_ctx: i32,
    pub num_predict: i32,
    pub think: Option<bool>,
    pub temperature: f32,
    pub timeout_secs: u64,
}

impl Default for GenerationConfig {
    fn default() -> Self {
        Self {
            num_ctx: 32768,
            num_predict: 2048,
            think: Some(false),
            temperature: 0.7,
            timeout_secs: 60,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatTurn {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub prompt_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    pub thinking_tokens: Option<i64>,
    pub ttft_ms: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct AiCallError {
    pub message: String,
    pub prompt_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    pub thinking_tokens: Option<i64>,
    pub done_reason: Option<String>,
}

impl AiCallError {
    fn from_msg(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            prompt_tokens: None,
            completion_tokens: None,
            thinking_tokens: None,
            done_reason: None,
        }
    }
}

// ============================================================================
// KEYRING STORAGE FOR GOOGLE AI STUDIO API KEY
// ============================================================================

fn keyring_entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .map_err(|e| format!("Failed to access Windows Credential Manager: {e}"))
}

pub fn load_api_key() -> Option<String> {
    if let Ok(entry) = keyring_entry() {
        if let Ok(secret) = entry.get_password() {
            let trimmed = secret.trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

pub fn save_api_key(api_key: &str) -> Result<(), String> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return Err("API key cannot be empty.".into());
    }
    let entry = keyring_entry()?;
    entry
        .set_password(trimmed)
        .map_err(|e| format!("Failed to save API key to Windows Credential Manager: {e}"))
}

pub fn delete_api_key() -> Result<(), String> {
    let entry = keyring_entry()?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Failed to delete API key: {e}")),
    }
}

pub fn mask_api_key(key: &str) -> String {
    let trimmed = key.trim();
    let len = trimmed.chars().count();
    if len <= 8 {
        return "••••••••".to_string();
    }
    let prefix: String = trimmed.chars().take(4).collect();
    let suffix: String = trimmed.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{prefix}••••••{suffix}")
}

// ============================================================================
// SQLITE PERSISTENCE FOR SELECTED MODELS
// ============================================================================

fn ensure_ai_settings_table(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS ai_settings (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            fast_model TEXT NOT NULL,
            deep_model TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );",
    )
    .map_err(|e| format!("Failed to initialize ai_settings table: {e}"))
}

pub fn load_model_settings(conn: &Connection) -> (String, String) {
    let default_fast = crate::ai::DEFAULT_FAST_MODEL.to_string();
    let default_deep = crate::ai::DEFAULT_DEEP_MODEL.to_string();
    if ensure_ai_settings_table(conn).is_err() {
        return (default_fast, default_deep);
    }
    let res = conn.query_row(
        "SELECT fast_model, deep_model FROM ai_settings WHERE id = 1",
        [],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    );
    match res {
        Ok((fast, deep)) => {
            let f = if fast.trim().is_empty() {
                default_fast
            } else {
                fast.trim().to_string()
            };
            let d = if deep.trim().is_empty() {
                default_deep
            } else {
                deep.trim().to_string()
            };
            (f, d)
        }
        Err(_) => (default_fast, default_deep),
    }
}

pub fn save_model_settings(
    conn: &Connection,
    fast_model: &str,
    deep_model: &str,
) -> Result<(String, String), String> {
    ensure_ai_settings_table(conn)?;
    let fast = normalize_model_id(fast_model);
    let deep = normalize_model_id(deep_model);
    if fast.is_empty() || deep.is_empty() {
        return Err("Model IDs cannot be empty.".into());
    }
    conn.execute(
        "INSERT INTO ai_settings (id, fast_model, deep_model, updated_at)
         VALUES (1, ?1, ?2, datetime('now'))
         ON CONFLICT(id) DO UPDATE SET
            fast_model = excluded.fast_model,
            deep_model = excluded.deep_model,
            updated_at = excluded.updated_at",
        params![fast, deep],
    )
    .map_err(|e| format!("Failed to save AI model settings: {e}"))?;
    Ok((fast, deep))
}

pub fn build_ai_config(conn: &Connection) -> AiConfig {
    let key = load_api_key();
    let (fast_model, deep_model) = load_model_settings(conn);
    AiConfig {
        provider: "gemini".to_string(),
        api_key_configured: key.is_some(),
        api_key_masked: key.as_deref().map(mask_api_key),
        fast_model,
        deep_model,
    }
}

pub fn normalize_model_id(model: &str) -> String {
    model
        .trim()
        .strip_prefix("models/")
        .unwrap_or(model.trim())
        .to_string()
}

// ============================================================================
// GEMINI API TYPES
// ============================================================================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiModelsListResponse {
    #[serde(default)]
    models: Vec<GeminiModelInfo>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiModelInfo {
    name: String,
    #[serde(default)]
    supported_generation_methods: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiStreamResponse {
    #[serde(default)]
    candidates: Vec<GeminiCandidate>,
    #[serde(default)]
    usage_metadata: Option<GeminiUsageMetadata>,
    #[serde(default)]
    error: Option<GeminiErrorBody>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiCandidate {
    #[serde(default)]
    content: Option<GeminiContent>,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GeminiContent {
    #[serde(default)]
    parts: Vec<GeminiPart>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiPart {
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    thought: Option<bool>,
    #[serde(default)]
    function_call: Option<GeminiFunctionCall>,
    #[serde(default)]
    thought_signature: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GeminiFunctionCall {
    name: String,
    #[serde(default)]
    args: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiUsageMetadata {
    #[serde(default)]
    prompt_token_count: Option<i64>,
    #[serde(default)]
    candidates_token_count: Option<i64>,
    #[serde(default)]
    thoughts_token_count: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct GeminiErrorBody {
    #[serde(default)]
    message: String,
}

// ============================================================================
// CLIENT
// ============================================================================

pub struct GeminiClient {
    http: reqwest::Client,
    base_url: String,
    api_key: String,
}

impl GeminiClient {
    pub fn new(api_key: &str) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| format!("Failed to build Gemini HTTP client: {e}"))?;

        Ok(Self {
            http,
            base_url: GEMINI_API_BASE.to_string(),
            api_key: api_key.trim().to_string(),
        })
    }

    pub async fn check_health(&self, expected_model: &str, deep_model: &str) -> AiHealth {
        let expected = normalize_model_id(expected_model);
        let deep = normalize_model_id(deep_model);
        let masked = Some(mask_api_key(&self.api_key));

        if self.api_key.is_empty() {
            return AiHealth {
                state: "unavailable".to_string(),
                provider: "gemini".to_string(),
                reachable: false,
                endpoint: self.base_url.clone(),
                default_model: expected,
                deep_model: deep,
                model_available: false,
                available_models: vec![],
                api_key_configured: false,
                api_key_masked: None,
                error: Some(
                    "Google AI Studio API key not configured. Open Settings to add your Gemini API key."
                        .to_string(),
                ),
            };
        }

        let url = format!("{}/models?pageSize=100", self.base_url);
        let resp = tokio::time::timeout(
            Duration::from_secs(12),
            self.http
                .get(&url)
                .header("x-goog-api-key", &self.api_key)
                .send(),
        )
        .await;

        match resp {
            Ok(Ok(r)) if r.status().is_success() => {
                match r.json::<GeminiModelsListResponse>().await {
                    Ok(parsed) => {
                        let mut available_models: Vec<String> = parsed
                            .models
                            .into_iter()
                            .filter(|m| {
                                m.supported_generation_methods
                                    .iter()
                                    .any(|method| method == "generateContent")
                            })
                            .map(|m| normalize_model_id(&m.name))
                            .filter(|id| is_chat_gemini_model(id))
                            .collect();
                        available_models.sort();
                        available_models.dedup();

                        let model_available = available_models.iter().any(|m| m == &expected);
                        AiHealth {
                            state: if model_available {
                                "ready".to_string()
                            } else {
                                "unavailable".to_string()
                            },
                            provider: "gemini".to_string(),
                            reachable: true,
                            endpoint: self.base_url.clone(),
                            default_model: expected.clone(),
                            deep_model: deep,
                            model_available,
                            available_models,
                            api_key_configured: true,
                            api_key_masked: masked,
                            error: if model_available {
                                None
                            } else {
                                Some(format!(
                                    "Model '{expected}' was not found for this API key. Pick another model in Settings."
                                ))
                            },
                        }
                    }
                    Err(e) => AiHealth {
                        state: "unavailable".to_string(),
                        provider: "gemini".to_string(),
                        reachable: true,
                        endpoint: self.base_url.clone(),
                        default_model: expected,
                        deep_model: deep,
                        model_available: false,
                        available_models: vec![],
                        api_key_configured: true,
                        api_key_masked: masked,
                        error: Some(format!("Invalid response from Google AI Studio: {e}")),
                    },
                }
            }
            Ok(Ok(r)) => {
                let status = r.status();
                let body = r.text().await.unwrap_or_default();
                let friendly = format_gemini_http_error(status.as_u16(), &body);
                AiHealth {
                    state: "unavailable".to_string(),
                    provider: "gemini".to_string(),
                    reachable: false,
                    endpoint: self.base_url.clone(),
                    default_model: expected,
                    deep_model: deep,
                    model_available: false,
                    available_models: vec![],
                    api_key_configured: true,
                    api_key_masked: masked,
                    error: Some(friendly),
                }
            }
            Ok(Err(e)) => AiHealth {
                state: "unavailable".to_string(),
                provider: "gemini".to_string(),
                reachable: false,
                endpoint: self.base_url.clone(),
                default_model: expected,
                deep_model: deep,
                model_available: false,
                available_models: vec![],
                api_key_configured: true,
                api_key_masked: masked,
                error: Some(format!(
                    "Unable to reach Google AI Studio ({e}). Check your internet connection."
                )),
            },
            Err(_) => AiHealth {
                state: "unavailable".to_string(),
                provider: "gemini".to_string(),
                reachable: false,
                endpoint: self.base_url.clone(),
                default_model: expected,
                deep_model: deep,
                model_available: false,
                available_models: vec![],
                api_key_configured: true,
                api_key_masked: masked,
                error: Some("Timed out connecting to Google AI Studio.".to_string()),
            },
        }
    }

    pub async fn chat_with_tools_stream_configured_detailed<F>(
        &self,
        model: &str,
        messages: &[ChatMessage],
        tools: Option<&[Value]>,
        cfg: GenerationConfig,
        cancel_rx: &mut watch::Receiver<bool>,
        mut on_delta: F,
    ) -> Result<ChatTurn, AiCallError>
    where
        F: FnMut(&str),
    {
        if *cancel_rx.borrow() {
            return Err(AiCallError::from_msg("AI request was cancelled."));
        }

        let model_id = normalize_model_id(model);
        let started_at = std::time::Instant::now();
        let url = format!(
            "{}/models/{}:streamGenerateContent?alt=sse",
            self.base_url, model_id
        );

        let payload = build_gemini_request_body(&model_id, messages, tools, &cfg);
        log::info!(
            "[NEXUS Gemini] dispatch model={} max_tokens={} temp={} tools={} timeout={}s",
            model_id,
            cfg.num_predict,
            cfg.temperature,
            tools.map(|t| t.len()).unwrap_or(0),
            cfg.timeout_secs
        );

        let request_fut = self
            .http
            .post(&url)
            .header("x-goog-api-key", &self.api_key)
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
                return Err(AiCallError::from_msg("AI request was cancelled."));
            }
            timed = tokio::time::timeout(Duration::from_secs(cfg.timeout_secs), request_fut) => {
                match timed {
                    Ok(Ok(r)) => r,
                    Ok(Err(e)) => {
                        return Err(AiCallError::from_msg(format!(
                            "Unable to reach Google AI Studio: {e}"
                        )));
                    }
                    Err(_) => {
                        return Err(AiCallError::from_msg(format!(
                            "Gemini request timed out after {} seconds.",
                            cfg.timeout_secs
                        )));
                    }
                }
            }
        };

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(AiCallError::from_msg(format_gemini_http_error(
                status.as_u16(),
                &text,
            )));
        }

        let mut line_buf = String::new();
        let mut raw_content = String::new();
        let mut tool_calls: Vec<ToolCall> = Vec::new();
        let mut done_reason: Option<String> = None;
        let mut prompt_tokens: Option<i64> = None;
        let mut completion_tokens: Option<i64> = None;
        let mut thinking_tokens: Option<i64> = None;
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
                    return Err(AiCallError::from_msg("AI request was cancelled."));
                }
                next = tokio::time::timeout(Duration::from_secs(cfg.timeout_secs), response.chunk()) => {
                    match next {
                        Ok(Ok(Some(bytes))) => bytes,
                        Ok(Ok(None)) => break,
                        Ok(Err(e)) => {
                            return Err(AiCallError {
                                message: format!("Stream error from Gemini: {e}"),
                                prompt_tokens,
                                completion_tokens,
                                thinking_tokens,
                                done_reason,
                            });
                        }
                        Err(_) => {
                            return Err(AiCallError {
                                message: "Gemini stream timed out.".into(),
                                prompt_tokens,
                                completion_tokens,
                                thinking_tokens,
                                done_reason,
                            });
                        }
                    }
                }
            };

            let chunk_str = String::from_utf8_lossy(&chunk);
            line_buf.push_str(&chunk_str);

            while let Some(newline_pos) = line_buf.find('\n') {
                let line = line_buf[..newline_pos].trim().to_string();
                line_buf.drain(..=newline_pos);
                if line.is_empty() || !line.starts_with("data:") {
                    continue;
                }
                let data = line.trim_start_matches("data:").trim();
                if data.is_empty() || data == "[DONE]" {
                    continue;
                }
                let mut wrapped_delta = |d: &str| {
                    if ttft_ms.is_none() && !d.is_empty() {
                        ttft_ms = Some(started_at.elapsed().as_millis() as i64);
                    }
                    on_delta(d);
                };
                process_sse_data(
                    data,
                    &mut raw_content,
                    &mut tool_calls,
                    &mut done_reason,
                    &mut prompt_tokens,
                    &mut completion_tokens,
                    &mut thinking_tokens,
                    &mut wrapped_delta,
                )
                .map_err(|e| AiCallError {
                    message: e,
                    prompt_tokens,
                    completion_tokens,
                    thinking_tokens,
                    done_reason: done_reason.clone(),
                })?;
                if ttft_ms.is_none() && !tool_calls.is_empty() {
                    ttft_ms = Some(started_at.elapsed().as_millis() as i64);
                }
            }
        }

        let trailing = line_buf.trim().to_string();
        if trailing.starts_with("data:") {
            let data = trailing.trim_start_matches("data:").trim();
            if !data.is_empty() && data != "[DONE]" {
                let mut wrapped_delta = |d: &str| {
                    if ttft_ms.is_none() && !d.is_empty() {
                        ttft_ms = Some(started_at.elapsed().as_millis() as i64);
                    }
                    on_delta(d);
                };
                process_sse_data(
                    data,
                    &mut raw_content,
                    &mut tool_calls,
                    &mut done_reason,
                    &mut prompt_tokens,
                    &mut completion_tokens,
                    &mut thinking_tokens,
                    &mut wrapped_delta,
                )
                .map_err(|e| AiCallError {
                    message: e,
                    prompt_tokens,
                    completion_tokens,
                    thinking_tokens,
                    done_reason: done_reason.clone(),
                })?;
            }
        }

        let clean_content = raw_content.trim().to_string();
        let duration_ms = started_at.elapsed().as_millis();
        log::info!(
            "[NEXUS Gemini] model={} duration_ms={} ttft_ms={:?} has_content={} tool_calls={} prompt_tokens={:?} completion_tokens={:?} thinking_tokens={:?} finish_reason={:?}",
            model_id,
            duration_ms,
            ttft_ms,
            !clean_content.is_empty(),
            tool_calls.len(),
            prompt_tokens,
            completion_tokens,
            thinking_tokens,
            done_reason
        );

        if clean_content.is_empty() && tool_calls.is_empty() {
            if done_reason.as_deref() == Some("MAX_TOKENS") {
                return Err(AiCallError {
                    message: format!(
                        "{model_id} reached the token limit before producing a reply. Please try again."
                    ),
                    prompt_tokens,
                    completion_tokens,
                    thinking_tokens,
                    done_reason,
                });
            }
            if let Some(ref reason) = done_reason {
                if reason == "SAFETY" || reason == "RECITATION" {
                    return Err(AiCallError {
                        message: format!("Gemini blocked the response (reason: {reason})."),
                        prompt_tokens,
                        completion_tokens,
                        thinking_tokens,
                        done_reason,
                    });
                }
            }
            return Err(AiCallError {
                message: "Gemini completed without returning any content or tool calls.".into(),
                prompt_tokens,
                completion_tokens,
                thinking_tokens,
                done_reason,
            });
        }

        Ok(ChatTurn {
            content: clean_content,
            tool_calls,
            prompt_tokens,
            completion_tokens,
            thinking_tokens,
            ttft_ms,
        })
    }
}

// ============================================================================
// HELPERS
// ============================================================================

fn is_chat_gemini_model(id: &str) -> bool {
    let lower = id.to_lowercase();
    if !lower.starts_with("gemini-") {
        return false;
    }
    let excluded = [
        "embedding",
        "imagen",
        "veo",
        "tts",
        "aqa",
        "audio",
        "robotics",
        "computer-use",
        "bisheng",
        "learnlm",
    ];
    !excluded.iter().any(|p| lower.contains(p))
}

fn format_gemini_http_error(status: u16, body: &str) -> String {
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
        400 if parsed_msg.to_lowercase().contains("api key") => {
            "Invalid Google AI Studio API key. Please check your key in Settings.".to_string()
        }
        401 | 403 => format!(
            "Google AI Studio API key rejected ({status}): {parsed_msg}"
        ),
        404 => format!("Selected Gemini model was not found ({status}): {parsed_msg}"),
        429 => format!(
            "Google AI Studio rate limit or quota exceeded (429): {parsed_msg}"
        ),
        _ => format!("Google AI Studio returned HTTP {status}: {parsed_msg}"),
    }
}

fn sanitize_schema_for_gemini(schema: &Value) -> Value {
    match schema {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                match k.as_str() {
                    "type" => {
                        if let Some(s) = v.as_str() {
                            out.insert(k.clone(), Value::String(s.to_lowercase()));
                        } else if let Some(arr) = v.as_array() {
                            // Handle JSON Schema union types like ["string", "null"]
                            let mut primary: Option<String> = None;
                            let mut nullable = false;
                            for item in arr {
                                if let Some(s) = item.as_str() {
                                    if s.eq_ignore_ascii_case("null") {
                                        nullable = true;
                                    } else if primary.is_none() {
                                        primary = Some(s.to_lowercase());
                                    }
                                }
                            }
                            if let Some(p) = primary {
                                out.insert("type".to_string(), Value::String(p));
                            }
                            if nullable {
                                out.insert("nullable".to_string(), Value::Bool(true));
                            }
                        }
                    }
                    "properties" => {
                        if let Some(props) = v.as_object() {
                            let mut clean_props = Map::new();
                            for (pk, pv) in props {
                                clean_props.insert(pk.clone(), sanitize_schema_for_gemini(pv));
                            }
                            out.insert(k.clone(), Value::Object(clean_props));
                        }
                    }
                    "items" => {
                        out.insert(k.clone(), sanitize_schema_for_gemini(v));
                    }
                    "description" | "required" | "enum" | "nullable" => {
                        out.insert(k.clone(), v.clone());
                    }
                    _ => {}
                }
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn convert_tools_to_gemini(tools: &[Value]) -> Vec<Value> {
    let mut declarations = Vec::new();
    for tool in tools {
        let func = tool.get("function").unwrap_or(tool);
        let Some(name) = func.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let description = func
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let mut decl = json!({
            "name": name,
            "description": description,
        });
        if let Some(params) = func.get("parameters") {
            let clean = sanitize_schema_for_gemini(params);
            if let Some(obj) = clean.as_object() {
                if !obj.is_empty() {
                    decl["parameters"] = clean;
                }
            }
        }
        declarations.push(decl);
    }
    declarations
}

fn build_gemini_request_body(
    model_id: &str,
    messages: &[ChatMessage],
    tools: Option<&[Value]>,
    cfg: &GenerationConfig,
) -> Value {
    let mut system_parts: Vec<Value> = Vec::new();
    let mut contents: Vec<Value> = Vec::new();

    for msg in messages {
        match msg.role.as_str() {
            "system" => {
                if !msg.content.trim().is_empty() {
                    system_parts.push(json!({ "text": msg.content }));
                }
            }
            "user" => {
                let part = json!({ "text": msg.content });
                // Gemini requires alternating roles; merge consecutive user turns into one
                if let Some(last) = contents.last_mut() {
                    if last.get("role").and_then(|v| v.as_str()) == Some("user") {
                        if let Some(arr) = last.get_mut("parts").and_then(|p| p.as_array_mut()) {
                            arr.push(part);
                            continue;
                        }
                    }
                }
                contents.push(json!({
                    "role": "user",
                    "parts": [part]
                }));
            }
            "assistant" | "model" => {
                let mut parts: Vec<Value> = Vec::new();
                if !msg.content.is_empty() {
                    parts.push(json!({ "text": msg.content }));
                }
                if let Some(ref tcs) = msg.tool_calls {
                    for tc in tcs {
                        let args = if tc.function.arguments.is_object() {
                            tc.function.arguments.clone()
                        } else {
                            json!({})
                        };
                        let mut part = json!({
                            "functionCall": {
                                "name": tc.function.name,
                                "args": args
                            }
                        });
                        if let Some(ref sig) = tc.thought_signature {
                            part["thoughtSignature"] = Value::String(sig.clone());
                        }
                        parts.push(part);
                    }
                }
                if !parts.is_empty() {
                    contents.push(json!({
                        "role": "model",
                        "parts": parts
                    }));
                }
            }
            "tool" => {
                let name = msg
                    .tool_name
                    .clone()
                    .unwrap_or_else(|| "tool_result".to_string());
                let response_val = serde_json::from_str::<Value>(&msg.content)
                    .map(|parsed| {
                        if parsed.is_object() {
                            parsed
                        } else {
                            json!({ "result": parsed })
                        }
                    })
                    .unwrap_or_else(|_| json!({ "result": msg.content }));
                let part = json!({
                    "functionResponse": {
                        "name": name,
                        "response": response_val
                    }
                });
                // Merge consecutive functionResponse parts into one user turn
                if let Some(last) = contents.last_mut() {
                    let is_user_fr = last.get("role").and_then(|v| v.as_str()) == Some("user")
                        && last
                            .get("parts")
                            .and_then(|p| p.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .all(|item| item.get("functionResponse").is_some())
                            })
                            .unwrap_or(false);
                    if is_user_fr {
                        if let Some(arr) = last.get_mut("parts").and_then(|p| p.as_array_mut()) {
                            arr.push(part);
                            continue;
                        }
                    }
                }
                contents.push(json!({
                    "role": "user",
                    "parts": [part]
                }));
            }
            _ => {}
        }
    }

    let mut gen_cfg = json!({
        "temperature": cfg.temperature,
        "maxOutputTokens": cfg.num_predict.max(256),
    });

    // Disable hidden thinking tokens ONLY on Gemini 2.5 non-pro models
    // (Gemini 3.x models reject thinkingBudget: 0 with HTTP 400 invalid argument)
    let lower_model = model_id.to_lowercase();
    if cfg.think == Some(false) && lower_model.contains("gemini-2.5-") && !lower_model.contains("-pro") {
        gen_cfg["thinkingConfig"] = json!({
            "thinkingBudget": 0
        });
    }

    let mut body = json!({
        "contents": contents,
        "generationConfig": gen_cfg
    });

    if !system_parts.is_empty() {
        body["systemInstruction"] = json!({ "parts": system_parts });
    }

    if let Some(tool_list) = tools {
        let decls = convert_tools_to_gemini(tool_list);
        if !decls.is_empty() {
            body["tools"] = json!([{ "functionDeclarations": decls }]);
        }
    }

    body
}

fn process_sse_data<F>(
    data: &str,
    raw_content: &mut String,
    tool_calls: &mut Vec<ToolCall>,
    done_reason: &mut Option<String>,
    prompt_tokens: &mut Option<i64>,
    completion_tokens: &mut Option<i64>,
    thinking_tokens: &mut Option<i64>,
    on_delta: &mut F,
) -> Result<(), String>
where
    F: FnMut(&str),
{
    let parsed: GeminiStreamResponse = serde_json::from_str(data)
        .map_err(|e| format!("Failed to parse Gemini stream chunk: {e}"))?;

    if let Some(err) = parsed.error {
        return Err(format!("Gemini error: {}", err.message));
    }

    if let Some(usage) = parsed.usage_metadata {
        if let Some(p) = usage.prompt_token_count {
            *prompt_tokens = Some(p);
        }
        if let Some(c) = usage.candidates_token_count {
            *completion_tokens = Some(c);
        }
        if let Some(t) = usage.thoughts_token_count {
            *thinking_tokens = Some(t);
        }
    }

    if let Some(candidate) = parsed.candidates.into_iter().next() {
        if let Some(reason) = candidate.finish_reason {
            *done_reason = Some(reason);
        }
        if let Some(content) = candidate.content {
            for part in content.parts {
                if part.thought == Some(true) {
                    continue;
                }
                if let Some(fc) = part.function_call {
                    tool_calls.push(ToolCall {
                        function: ToolFunctionCall {
                            name: fc.name,
                            arguments: fc.args,
                        },
                        thought_signature: part.thought_signature,
                    });
                }
                if let Some(text) = part.text {
                    if !text.is_empty() {
                        raw_content.push_str(&text);
                        on_delta(&text);
                    }
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mask_and_normalize() {
        assert_eq!(mask_api_key("AIzaSyAbCdEfGh1234"), "AIza••••••1234");
        assert_eq!(mask_api_key("short"), "••••••••");
        assert_eq!(
            normalize_model_id("models/gemini-2.5-flash"),
            "gemini-2.5-flash"
        );
    }

    #[test]
    fn test_sse_parses_text_thought_and_function_call() {
        let mut content = String::new();
        let mut calls = Vec::new();
        let mut reason = None;
        let mut pt = None;
        let mut ct = None;
        let mut tt = None;
        let mut streamed = String::new();
        let mut on_delta = |d: &str| streamed.push_str(d);

        let chunk1 = r#"{"candidates":[{"content":{"parts":[{"text":"thinking...","thought":true},{"text":"Hello "}]}}]}"#;
        process_sse_data(
            chunk1,
            &mut content,
            &mut calls,
            &mut reason,
            &mut pt,
            &mut ct,
            &mut tt,
            &mut on_delta,
        )
        .unwrap();

        let chunk2 = r#"{"candidates":[{"content":{"parts":[{"functionCall":{"name":"create_task","args":{"title":"Test"}},"thoughtSignature":"sig123"}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":100,"candidatesTokenCount":20,"thoughtsTokenCount":15}}"#;
        process_sse_data(
            chunk2,
            &mut content,
            &mut calls,
            &mut reason,
            &mut pt,
            &mut ct,
            &mut tt,
            &mut on_delta,
        )
        .unwrap();

        assert_eq!(streamed, "Hello ");
        assert_eq!(content, "Hello ");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].function.name, "create_task");
        assert_eq!(calls[0].thought_signature.as_deref(), Some("sig123"));
        assert_eq!(reason.as_deref(), Some("STOP"));
        assert_eq!(pt, Some(100));
        assert_eq!(ct, Some(20));
        assert_eq!(tt, Some(15));
    }

    #[test]
    fn test_sanitize_schema_handles_union_types() {
        let schema = json!({
            "type": "object",
            "properties": {
                "dueAt": { "type": ["string", "null"], "description": "Optional date" }
            },
            "required": []
        });
        let cleaned = sanitize_schema_for_gemini(&schema);
        assert_eq!(cleaned["properties"]["dueAt"]["type"], "string");
        assert_eq!(cleaned["properties"]["dueAt"]["nullable"], true);
    }
}
