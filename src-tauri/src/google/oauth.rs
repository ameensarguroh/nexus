use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use keyring::Entry;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;
use uuid::Uuid;

use super::GoogleAuthState;

const KEYRING_SERVICE: &str = "nexus-desktop";
const KEYRING_USER: &str = "google-oauth-v1";

pub const GOOGLE_SCOPES: &[&str] = &[
    "openid",
    "email",
    "profile",
    "https://www.googleapis.com/auth/calendar",
    "https://www.googleapis.com/auth/tasks",
    "https://www.googleapis.com/auth/drive.file",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleAuthStatus {
    pub connected: bool,
    pub email: Option<String>,
    pub status: String, // "connected" | "disconnected" | "expired" | "error"
    pub expires_at: Option<String>,
    pub scopes: Vec<String>,
    pub has_client_config: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct GoogleInstalledWrapper {
    installed: Option<GoogleClientConfig>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GoogleClientConfig {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub auth_uri: Option<String>,
    pub token_uri: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredCredentials {
    refresh_token: String,
    email: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleTokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    scope: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

fn parse_scope_list(raw: Option<&str>) -> Option<Vec<String>> {
    let text = raw?.trim();
    if text.is_empty() {
        return None;
    }
    Some(text.split_whitespace().map(String::from).collect())
}

#[derive(Debug, Deserialize)]
struct GoogleUserInfo {
    email: Option<String>,
}

// ============================================================================
// PKCE & STATE HELPERS
// ============================================================================

pub fn generate_pkce_pair() -> (String, String) {
    let mut raw = [0u8; 32];
    let u1 = Uuid::new_v4();
    let u2 = Uuid::new_v4();
    raw[..16].copy_from_slice(u1.as_bytes());
    raw[16..].copy_from_slice(u2.as_bytes());

    let verifier = URL_SAFE_NO_PAD.encode(raw);
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);
    (verifier, challenge)
}

pub fn verify_pkce_pair(verifier: &str, challenge: &str) -> bool {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest) == challenge
}

pub fn generate_state() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub fn build_auth_url(
    client: &GoogleClientConfig,
    redirect_uri: &str,
    state: &str,
    code_challenge: &str,
) -> Result<String, String> {
    let base = client
        .auth_uri
        .as_deref()
        .unwrap_or("https://accounts.google.com/o/oauth2/v2/auth");
    let mut url = Url::parse(base).map_err(|e| format!("Invalid auth URI: {e}"))?;
    let scope_str = GOOGLE_SCOPES.join(" ");

    url.query_pairs_mut()
        .append_pair("client_id", &client.client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", &scope_str)
        .append_pair("state", state)
        .append_pair("code_challenge", code_challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");

    Ok(url.to_string())
}

pub fn validate_callback_request(
    request_target: &str,
    expected_state: &str,
) -> Result<String, String> {
    let dummy = format!("http://127.0.0.1{request_target}");
    let url = Url::parse(&dummy).map_err(|e| format!("Malformed OAuth callback URL: {e}"))?;

    let mut code: Option<String> = None;
    let mut state: Option<String> = None;
    let mut oauth_error: Option<String> = None;
    let mut error_desc: Option<String> = None;

    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            "error" => oauth_error = Some(v.into_owned()),
            "error_description" => error_desc = Some(v.into_owned()),
            _ => {}
        }
    }

    if let Some(err) = oauth_error {
        let detail = error_desc.unwrap_or(err.clone());
        return Err(format!("Google authorization was not completed: {detail}"));
    }

    match state {
        Some(ref s) if s == expected_state => {}
        _ => return Err("OAuth state mismatch (CSRF validation failed).".into()),
    }

    code.filter(|c| !c.trim().is_empty())
        .ok_or_else(|| "Google OAuth callback did not include an authorization code.".into())
}

// ============================================================================
// LOCAL CLIENT CONFIG LOADER (NEVER LOGGED OR SENT TO FRONTEND)
// ============================================================================

pub fn load_client_config(app_data_dir: &Path) -> Result<GoogleClientConfig, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(env_path) = std::env::var("NEXUS_GOOGLE_CLIENT_JSON") {
        if !env_path.trim().is_empty() {
            candidates.push(PathBuf::from(env_path));
        }
    }
    candidates.push(app_data_dir.join("google_oauth_client.json"));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("api.json"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("api.json"));
        }
    }

    for path in candidates {
        if path.exists() {
            let raw = fs::read_to_string(&path)
                .map_err(|e| format!("Failed to read OAuth client config: {e}"))?;
            let wrapper: GoogleInstalledWrapper = serde_json::from_str(&raw)
                .map_err(|e| format!("Invalid Google OAuth client JSON format: {e}"))?;
            if let Some(cfg) = wrapper.installed {
                if !cfg.client_id.trim().is_empty() {
                    return Ok(cfg);
                }
            }
        }
    }

    Err("Google OAuth client configuration file (api.json or google_oauth_client.json) was not found locally.".into())
}

// ============================================================================
// WINDOWS CREDENTIAL MANAGER STORAGE
// ============================================================================

fn keyring_entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .map_err(|e| format!("Failed to access Windows Credential Manager: {e}"))
}

fn save_stored_credentials(creds: &StoredCredentials) -> Result<(), String> {
    let json = serde_json::to_string(creds)
        .map_err(|e| format!("Failed to serialize credentials: {e}"))?;
    keyring_entry()?
        .set_password(&json)
        .map_err(|e| format!("Failed to store refresh token in Windows Credential Manager: {e}"))
}

fn load_stored_credentials() -> Result<Option<StoredCredentials>, String> {
    match keyring_entry()?.get_password() {
        Ok(raw) => {
            let parsed: StoredCredentials = serde_json::from_str(&raw)
                .map_err(|_| "Stored Google credentials in Credential Manager are corrupted.".to_string())?;
            Ok(Some(parsed))
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Failed to read Windows Credential Manager: {e}")),
    }
}

fn clear_stored_credentials() -> Result<(), String> {
    match keyring_entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Failed to clear Windows Credential Manager: {e}")),
    }
}

fn open_system_browser(url: &str) -> Result<(), String> {
    Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()
        .map_err(|e| format!("Failed to open system browser: {e}"))?;
    Ok(())
}

// ============================================================================
// OAUTH FLOW, REFRESH & STATUS
// ============================================================================

pub async fn connect_google_flow(state: &GoogleAuthState) -> Result<GoogleAuthStatus, String> {
    let client_cfg = load_client_config(&state.app_data_dir)?;
    let (verifier, challenge) = generate_pkce_pair();
    let csrf_state = generate_state();

    // Bind exclusively to 127.0.0.1 on an ephemeral port
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed to bind loopback OAuth listener: {e}"))?;
    let local_addr = listener
        .local_addr()
        .map_err(|e| format!("Failed to inspect loopback port: {e}"))?;
    let redirect_uri = format!("http://127.0.0.1:{}/callback", local_addr.port());

    let auth_url = build_auth_url(&client_cfg, &redirect_uri, &csrf_state, &challenge)?;
    open_system_browser(&auth_url)?;

    // Wait up to 180 seconds for callback
    let accept_res = tokio::time::timeout(Duration::from_secs(180), listener.accept()).await;
    let (mut socket, _) = match accept_res {
        Ok(Ok(pair)) => pair,
        Ok(Err(e)) => return Err(format!("Loopback listener failed: {e}")),
        Err(_) => return Err("Google sign-in timed out after 3 minutes. Please try again.".into()),
    };

    let mut buf = [0u8; 4096];
    let n = socket
        .read(&mut buf)
        .await
        .map_err(|e| format!("Failed to read OAuth callback request: {e}"))?;
    let req_text = String::from_utf8_lossy(&buf[..n]);
    let first_line = req_text.lines().next().unwrap_or("");
    let target = first_line.split_whitespace().nth(1).unwrap_or("/");

    let auth_code = match validate_callback_request(target, &csrf_state) {
        Ok(code) => {
            let html = "<!doctype html><html><body style='font-family:sans-serif;background:#0c1118;color:#fff;display:flex;align-items:center;justify-content:center;height:100vh'><div><h2>NEXUS Connected</h2><p>Google authentication succeeded. You can close this tab and return to NEXUS.</p></div></body></html>";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                html.len(),
                html
            );
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.shutdown().await;
            code
        }
        Err(err) => {
            let html = format!("<!doctype html><html><body style='font-family:sans-serif;background:#0c1118;color:#fff;display:flex;align-items:center;justify-content:center;height:100vh'><div><h2>Authentication Cancelled</h2><p>{err}</p></div></body></html>");
            let resp = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                html.len(),
                html
            );
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.shutdown().await;
            return Err(err);
        }
    };

    // Exchange authorization code for tokens in Rust
    let token_url = client_cfg
        .token_uri
        .as_deref()
        .unwrap_or("https://oauth2.googleapis.com/token");
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let mut form: Vec<(&str, &str)> = vec![
        ("code", &auth_code),
        ("client_id", &client_cfg.client_id),
        ("redirect_uri", &redirect_uri),
        ("grant_type", "authorization_code"),
        ("code_verifier", &verifier),
    ];
    if let Some(ref secret) = client_cfg.client_secret {
        if !secret.trim().is_empty() {
            form.push(("client_secret", secret));
        }
    }

    let token_resp = http
        .post(token_url)
        .form(&form)
        .send()
        .await
        .map_err(|e| format!("Failed to reach Google token endpoint: {e}"))?;

    let parsed: GoogleTokenResponse = token_resp
        .json()
        .await
        .map_err(|e| format!("Invalid Google token response: {e}"))?;

    if let Some(err) = parsed.error {
        let desc = parsed.error_description.unwrap_or(err);
        return Err(format!("Google token exchange failed: {desc}"));
    }

    let access_token = parsed
        .access_token
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "Google did not return an access token.".to_string())?;
    let refresh_token = parsed
        .refresh_token
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "Google did not return a refresh token. Please remove NEXUS access in your Google Account and reconnect.".to_string())?;
    let expires_in = parsed.expires_in.unwrap_or(3600);
    let expires_at: DateTime<Utc> = Utc::now() + ChronoDuration::seconds(expires_in);

    let granted = parse_scope_list(parsed.scope.as_deref());

    // Fetch user email
    let userinfo: GoogleUserInfo = http
        .get("https://openidconnect.googleapis.com/v1/userinfo")
        .bearer_auth(&access_token)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Google user profile: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid Google userinfo response: {e}"))?;

    save_stored_credentials(&StoredCredentials {
        refresh_token,
        email: userinfo.email.clone(),
    })?;

    if let Ok(mut cache) = state.cache.lock() {
        cache.access_token = Some(access_token);
        cache.expires_at = Some(expires_at);
        cache.email = userinfo.email;
        cache.granted_scopes = granted;
        cache.last_error = None;
    }

    Ok(get_auth_status(state))
}

pub async fn refresh_google_access_token(state: &GoogleAuthState) -> Result<GoogleAuthStatus, String> {
    let client_cfg = load_client_config(&state.app_data_dir)?;
    let stored = load_stored_credentials()?
        .ok_or_else(|| "No Google account is connected.".to_string())?;

    let token_url = client_cfg
        .token_uri
        .as_deref()
        .unwrap_or("https://oauth2.googleapis.com/token");
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let mut form: Vec<(&str, &str)> = vec![
        ("client_id", &client_cfg.client_id),
        ("refresh_token", &stored.refresh_token),
        ("grant_type", "refresh_token"),
    ];
    if let Some(ref secret) = client_cfg.client_secret {
        if !secret.trim().is_empty() {
            form.push(("client_secret", secret));
        }
    }

    let token_resp = http
        .post(token_url)
        .form(&form)
        .send()
        .await
        .map_err(|e| format!("Failed to reach Google token endpoint: {e}"))?;

    let parsed: GoogleTokenResponse = token_resp
        .json()
        .await
        .map_err(|e| format!("Invalid Google refresh response: {e}"))?;

    if let Some(err) = parsed.error {
        let is_revoked = err == "invalid_grant";
        let desc = parsed.error_description.unwrap_or(err);
        if is_revoked {
            let _ = clear_stored_credentials();
            if let Ok(mut cache) = state.cache.lock() {
                cache.access_token = None;
                cache.expires_at = None;
                cache.email = None;
                cache.last_error = Some(
                    "Google authorization was revoked or expired. Please reconnect your Google account."
                        .into(),
                );
            }
            return Err(
                "Google authorization was revoked or expired. Please reconnect your Google account."
                    .into(),
            );
        }
        return Err(format!("Google token refresh failed: {desc}"));
    }

    let access_token = parsed
        .access_token
        .filter(|t| !t.is_empty())
        .ok_or_else(|| "Google did not return a refreshed access token.".to_string())?;
    let expires_in = parsed.expires_in.unwrap_or(3600);
    let expires_at = Utc::now() + ChronoDuration::seconds(expires_in);

    let granted = parse_scope_list(parsed.scope.as_deref());

    if let Ok(mut cache) = state.cache.lock() {
        cache.access_token = Some(access_token);
        cache.expires_at = Some(expires_at);
        cache.email = stored.email;
        if granted.is_some() {
            cache.granted_scopes = granted;
        }
        cache.last_error = None;
    }

    Ok(get_auth_status(state))
}

/// Returns a valid in-memory access token, automatically refreshing via Windows Credential Manager if expired.
pub async fn get_valid_access_token(state: &GoogleAuthState) -> Result<String, String> {
    {
        if let Ok(cache) = state.cache.lock() {
            if let (Some(token), Some(exp)) = (&cache.access_token, cache.expires_at) {
                if exp > Utc::now() + ChronoDuration::seconds(60) {
                    return Ok(token.clone());
                }
            }
        }
    }

    let _ = refresh_google_access_token(state).await?;
    let cache = state
        .cache
        .lock()
        .map_err(|_| "Google auth cache lock poisoned".to_string())?;
    cache
        .access_token
        .clone()
        .ok_or_else(|| "Google access token unavailable after refresh.".to_string())
}

pub fn disconnect_google(state: &GoogleAuthState) -> Result<GoogleAuthStatus, String> {
    clear_stored_credentials()?;
    if let Ok(mut cache) = state.cache.lock() {
        cache.access_token = None;
        cache.expires_at = None;
        cache.email = None;
        cache.granted_scopes = None;
        cache.last_error = None;
    }
    Ok(get_auth_status(state))
}

pub fn get_auth_status(state: &GoogleAuthState) -> GoogleAuthStatus {
    let has_client_config = load_client_config(&state.app_data_dir).is_ok();
    let stored = load_stored_credentials();

    let (cache_email, cache_expires, cache_scopes, cache_err) = match state.cache.lock() {
        Ok(c) => (
            c.email.clone(),
            c.expires_at,
            c.granted_scopes.clone(),
            c.last_error.clone(),
        ),
        Err(_) => (None, None, None, Some("Auth state lock poisoned".into())),
    };

    match stored {
        Ok(Some(creds)) => {
            let expired = cache_expires
                .map(|exp| exp <= Utc::now())
                .unwrap_or(false);
            GoogleAuthStatus {
                connected: true,
                email: cache_email.or(creds.email),
                status: if expired {
                    "expired".into()
                } else {
                    "connected".into()
                },
                expires_at: cache_expires.map(|d| d.to_rfc3339()),
                scopes: cache_scopes
                    .unwrap_or_else(|| GOOGLE_SCOPES.iter().map(|s| (*s).to_string()).collect()),
                has_client_config,
                error: cache_err,
            }
        }
        Ok(None) => GoogleAuthStatus {
            connected: false,
            email: None,
            status: if cache_err.is_some() {
                "error".into()
            } else {
                "disconnected".into()
            },
            expires_at: None,
            scopes: vec![],
            has_client_config,
            error: cache_err,
        },
        Err(err) => GoogleAuthStatus {
            connected: false,
            email: None,
            status: "error".into(),
            expires_at: None,
            scopes: vec![],
            has_client_config,
            error: Some(err),
        },
    }
}
