pub mod calendar;
pub mod drive;
pub mod oauth;
pub mod tasks;

use chrono::{DateTime, Utc};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Default)]
pub struct GoogleTokenCache {
    pub access_token: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub email: Option<String>,
    pub granted_scopes: Option<Vec<String>>,
    pub last_error: Option<String>,
}

pub struct GoogleAuthState {
    pub cache: Mutex<GoogleTokenCache>,
    pub app_data_dir: PathBuf,
}

impl GoogleAuthState {
    pub fn new(app_data_dir: PathBuf) -> Self {
        Self {
            cache: Mutex::new(GoogleTokenCache::default()),
            app_data_dir,
        }
    }
}
