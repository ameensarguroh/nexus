use chrono::{Duration, Utc};
use keyring::Entry;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;

const KEYRING_SERVICE: &str = "nexus-desktop";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderMeta {
    pub id: &'static str,
    pub label: &'static str,
    pub base_url: &'static str,
    pub keyring_user: &'static str,
    pub default_model: &'static str,
    pub key_url: &'static str,
    pub key_placeholder: &'static str,
}

pub const PROVIDERS: &[ProviderMeta] = &[
    ProviderMeta {
        id: "gemini",
        label: "Google AI Studio",
        base_url: "https://generativelanguage.googleapis.com/v1beta",
        keyring_user: "gemini-api-key-v1",
        default_model: "gemini-3.5-flash-lite",
        key_url: "https://aistudio.google.com/apikey",
        key_placeholder: "AIza…",
    },
    ProviderMeta {
        id: "groq",
        label: "Groq",
        base_url: "https://api.groq.com/openai/v1",
        keyring_user: "groq-api-key-v1",
        default_model: "llama-3.3-70b-versatile",
        key_url: "https://console.groq.com/keys",
        key_placeholder: "gsk_…",
    },
    ProviderMeta {
        id: "openai",
        label: "OpenAI",
        base_url: "https://api.openai.com/v1",
        keyring_user: "openai-api-key-v1",
        default_model: "gpt-4o-mini",
        key_url: "https://platform.openai.com/api-keys",
        key_placeholder: "sk-…",
    },
    ProviderMeta {
        id: "openrouter",
        label: "OpenRouter",
        base_url: "https://openrouter.ai/api/v1",
        keyring_user: "openrouter-api-key-v1",
        default_model: "meta-llama/llama-3.3-70b-instruct:free",
        key_url: "https://openrouter.ai/keys",
        key_placeholder: "sk-or-…",
    },
];

pub fn provider_meta(provider: &str) -> Option<&'static ProviderMeta> {
    let lower = provider.trim().to_lowercase();
    PROVIDERS.iter().find(|p| p.id == lower)
}

pub fn parse_model_spec(spec: &str) -> (&'static str, String) {
    let trimmed = spec.trim();
    if let Some((prefix, rest)) = trimmed.split_once(':') {
        let lower = prefix.trim().to_lowercase();
        if let Some(meta) = provider_meta(&lower) {
            let model = rest.trim().to_string();
            return (
                meta.id,
                if model.is_empty() {
                    meta.default_model.to_string()
                } else {
                    model
                },
            );
        }
    }
    ("gemini", trimmed.to_string())
}

pub fn format_model_spec(provider: &str, model: &str) -> String {
    format!("{}:{}", provider.trim().to_lowercase(), model.trim())
}

// ============================================================================
// KEYRING HELPERS
// ============================================================================

fn entry_for(provider: &str) -> Result<Entry, String> {
    let meta = provider_meta(provider)
        .ok_or_else(|| format!("Unsupported AI provider: {provider}"))?;
    Entry::new(KEYRING_SERVICE, meta.keyring_user)
        .map_err(|e| format!("Failed to access Windows Credential Manager: {e}"))
}

pub fn load_provider_key(provider: &str) -> Option<String> {
    let entry = entry_for(provider).ok()?;
    let secret = entry.get_password().ok()?;
    let trimmed = secret.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

pub fn save_provider_key(provider: &str, api_key: &str) -> Result<(), String> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return Err("API key cannot be empty.".into());
    }
    let entry = entry_for(provider)?;
    entry
        .set_password(trimmed)
        .map_err(|e| format!("Failed to save API key to Windows Credential Manager: {e}"))
}

pub fn delete_provider_key(provider: &str) -> Result<(), String> {
    let entry = entry_for(provider)?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Failed to delete API key: {e}")),
    }
}

pub fn mask_key(key: &str) -> String {
    let trimmed = key.trim();
    let len = trimmed.chars().count();
    if len <= 8 {
        return "••••••••".to_string();
    }
    let prefix: String = trimmed.chars().take(4).collect();
    let suffix: String = trimmed
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}••••••{suffix}")
}

// ============================================================================
// PUBLIC API TYPES
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfigInfo {
    pub id: String,
    pub label: String,
    pub configured: bool,
    pub masked_key: Option<String>,
    pub default_model: String,
    pub key_url: String,
    pub key_placeholder: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableModelOption {
    pub provider: String,
    pub provider_label: String,
    pub model_id: String,
    pub spec: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderRateLimit {
    pub provider: String,
    pub provider_label: String,
    pub requests_limit: Option<i64>,
    pub requests_remaining: Option<i64>,
    pub requests_reset: Option<String>,
    pub tokens_limit: Option<i64>,
    pub tokens_remaining: Option<i64>,
    pub tokens_reset: Option<String>,
    pub rpm_used_60s: i64,
    pub tpm_used_60s: i64,
    pub avg_latency_ms: i64,
    pub last_updated_at: Option<String>,
}

#[derive(Default)]
pub struct RateLimitTracker {
    headers_by_provider: Mutex<HashMap<String, ProviderRateLimit>>,
}

impl RateLimitTracker {
    pub fn record_headers(
        &self,
        provider: &str,
        req_limit: Option<i64>,
        req_rem: Option<i64>,
        req_reset: Option<String>,
        tok_limit: Option<i64>,
        tok_rem: Option<i64>,
        tok_reset: Option<String>,
    ) {
        if req_limit.is_none()
            && req_rem.is_none()
            && tok_limit.is_none()
            && tok_rem.is_none()
            && req_reset.is_none()
            && tok_reset.is_none()
        {
            return;
        }
        let label = provider_meta(provider)
            .map(|m| m.label.to_string())
            .unwrap_or_else(|| provider.to_string());
        if let Ok(mut guard) = self.headers_by_provider.lock() {
            guard.insert(
                provider.to_string(),
                ProviderRateLimit {
                    provider: provider.to_string(),
                    provider_label: label,
                    requests_limit: req_limit,
                    requests_remaining: req_rem,
                    requests_reset: req_reset,
                    tokens_limit: tok_limit,
                    tokens_remaining: tok_rem,
                    tokens_reset: tok_reset,
                    rpm_used_60s: 0,
                    tpm_used_60s: 0,
                    avg_latency_ms: 0,
                    last_updated_at: Some(Utc::now().to_rfc3339()),
                },
            );
        }
    }

    pub fn snapshot(&self, conn: &Connection) -> Vec<ProviderRateLimit> {
        let cutoff = (Utc::now() - Duration::seconds(60)).to_rfc3339();
        let headers = self
            .headers_by_provider
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        let mut out = Vec::new();
        for meta in PROVIDERS {
            let has_key = load_provider_key(meta.id).is_some();
            let cached = headers.get(meta.id).cloned();

            // Compute sliding 60s RPM, TPM, and avg latency from ai_usage_logs
            let mut rpm = 0_i64;
            let mut tpm = 0_i64;
            let mut avg_ms = 0_i64;
            let prefix = format!("{}:%", meta.id);

            let query_res = if meta.id == "gemini" {
                conn.query_row(
                    "SELECT COUNT(*), COALESCE(SUM(COALESCE(total_tokens, 0)), 0), COALESCE(AVG(duration_ms), 0)
                     FROM ai_usage_logs
                     WHERE created_at >= ?1 AND (model LIKE ?2 OR model NOT LIKE '%:%')",
                    params![cutoff, prefix],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, f64>(2)?)),
                )
            } else {
                conn.query_row(
                    "SELECT COUNT(*), COALESCE(SUM(COALESCE(total_tokens, 0)), 0), COALESCE(AVG(duration_ms), 0)
                     FROM ai_usage_logs
                     WHERE created_at >= ?1 AND model LIKE ?2",
                    params![cutoff, prefix],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, f64>(2)?)),
                )
            };

            if let Ok((r, t, d)) = query_res {
                rpm = r;
                tpm = t;
                avg_ms = d.round() as i64;
            }

            if !has_key && cached.is_none() && rpm == 0 {
                continue;
            }

            let mut snap = cached.unwrap_or_else(|| ProviderRateLimit {
                provider: meta.id.to_string(),
                provider_label: meta.label.to_string(),
                ..Default::default()
            });
            snap.rpm_used_60s = rpm;
            snap.tpm_used_60s = tpm;
            snap.avg_latency_ms = avg_ms;
            if snap.last_updated_at.is_none() {
                snap.last_updated_at = Some(Utc::now().to_rfc3339());
            }
            out.push(snap);
        }
        out
    }
}

pub fn list_provider_configs() -> Vec<ProviderConfigInfo> {
    PROVIDERS
        .iter()
        .map(|meta| {
            let key = load_provider_key(meta.id);
            ProviderConfigInfo {
                id: meta.id.to_string(),
                label: meta.label.to_string(),
                configured: key.is_some(),
                masked_key: key.as_deref().map(mask_key),
                default_model: meta.default_model.to_string(),
                key_url: meta.key_url.to_string(),
                key_placeholder: meta.key_placeholder.to_string(),
            }
        })
        .collect()
}
