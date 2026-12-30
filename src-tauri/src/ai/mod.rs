pub mod action_engine;
pub mod briefing;
pub mod context;
pub mod deterministic;
pub mod gemini;
pub mod intent;
pub mod memory;
pub mod openai_compat;
pub mod providers;
pub mod tools;
pub mod usage;

use std::collections::HashMap;
use std::sync::Mutex;
use tokio::sync::watch;

pub const DEFAULT_AI_ENDPOINT: &str = gemini::GEMINI_API_BASE;
pub const DEFAULT_FAST_MODEL: &str = "gemini-3.5-flash-lite";
pub const DEFAULT_DEEP_MODEL: &str = "gemini-3.5-flash-lite";
pub const DEFAULT_AI_MODEL: &str = DEFAULT_FAST_MODEL;

pub struct AiState {
    pub endpoint: String,
    pub default_model: String,
    cancel_tokens: Mutex<HashMap<String, watch::Sender<bool>>>,
    pub briefing_lock: tokio::sync::Mutex<()>,
    pub rate_limits: providers::RateLimitTracker,
}

impl AiState {
    pub fn new() -> Self {
        Self {
            endpoint: DEFAULT_AI_ENDPOINT.to_string(),
            default_model: DEFAULT_AI_MODEL.to_string(),
            cancel_tokens: Mutex::new(HashMap::new()),
            briefing_lock: tokio::sync::Mutex::new(()),
            rate_limits: providers::RateLimitTracker::default(),
        }
    }

    pub fn begin_request(&self, conversation_id: &str) -> watch::Receiver<bool> {
        let (tx, rx) = watch::channel(false);
        if let Ok(mut guard) = self.cancel_tokens.lock() {
            if let Some(prev) = guard.insert(conversation_id.to_string(), tx) {
                let _ = prev.send(true);
            }
        }
        rx
    }

    pub fn finish_request(&self, conversation_id: &str) {
        if let Ok(mut guard) = self.cancel_tokens.lock() {
            guard.remove(conversation_id);
        }
    }

    pub fn cancel_request(&self, conversation_id: Option<&str>) -> bool {
        if let Ok(mut guard) = self.cancel_tokens.lock() {
            if let Some(id) = conversation_id {
                if let Some(tx) = guard.remove(id) {
                    let _ = tx.send(true);
                    return true;
                }
                return false;
            }
            if guard.is_empty() {
                return false;
            }
            for (_, tx) in guard.drain() {
                let _ = tx.send(true);
            }
            return true;
        }
        false
    }
}
