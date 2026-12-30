use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::db::DbState;
use crate::google::GoogleAuthState;
use crate::google::oauth::{
    get_auth_status, get_valid_access_token, refresh_google_access_token,
};

const DRIVE_API_BASE: &str = "https://www.googleapis.com/drive/v3";
const DRIVE_UPLOAD_BASE: &str = "https://www.googleapis.com/upload/drive/v3";
const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const SHORTCUT_MIME: &str = "application/vnd.google-apps.shortcut";
const MAX_ANCESTRY_DEPTH: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveStatus {
    pub connected: bool,
    pub has_drive_scope: bool,
    pub account_email: Option<String>,
    pub root_folder_id: Option<String>,
    pub root_folder_name: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveItem {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub is_folder: bool,
    pub size: Option<i64>,
    pub modified_time: Option<String>,
    pub parents: Vec<String>,
    pub web_view_link: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DriveFileApiMeta {
    id: String,
    name: Option<String>,
    mime_type: Option<String>,
    size: Option<String>,
    modified_time: Option<String>,
    parents: Option<Vec<String>>,
    web_view_link: Option<String>,
    trashed: Option<bool>,
    shortcut_details: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DriveFileListResponse {
    files: Option<Vec<DriveFileApiMeta>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveDownloadedFile {
    pub name: String,
    pub mime_type: String,
    pub data_base64: String,
}

#[derive(Debug, Clone)]
pub struct DriveNodeMeta {
    pub id: String,
    pub mime_type: String,
    pub parents: Vec<String>,
    pub trashed: bool,
    pub is_shortcut: bool,
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("Failed to initialize Drive HTTP client: {e}"))
}

fn api_meta_to_drive_item(m: DriveFileApiMeta) -> DriveItem {
    let mime = m.mime_type.unwrap_or_default();
    let is_folder = mime == FOLDER_MIME;
    DriveItem {
        id: m.id,
        name: m.name.unwrap_or_else(|| "Untitled".to_string()),
        mime_type: mime,
        is_folder,
        size: m.size.and_then(|s| s.parse::<i64>().ok()),
        modified_time: m.modified_time,
        parents: m.parents.unwrap_or_default(),
        web_view_link: m.web_view_link,
    }
}

/// Pure, testable central authorization check.
/// Walks `parents` up from `target_id` to `root_folder_id`.
/// Blocks:
/// - shortcuts (`is_shortcut == true` or `mime_type == shortcut`)
/// - trashed items
/// - any item whose ancestry does not reach `root_folder_id`
pub fn verify_item_within_root(
    root_folder_id: &str,
    target_id: &str,
    require_folder: bool,
    nodes: &HashMap<String, DriveNodeMeta>,
) -> Result<(), String> {
    let root = root_folder_id.trim();
    let target = target_id.trim();
    if root.is_empty() {
        return Err("No Google Drive root folder is selected.".to_string());
    }
    if target.is_empty() {
        return Err("Target Drive item ID cannot be empty.".to_string());
    }

    let first = nodes
        .get(target)
        .ok_or_else(|| format!("Drive item '{target}' is not accessible."))?;

    if first.is_shortcut || first.mime_type == SHORTCUT_MIME {
        return Err("Access denied: Google Drive shortcuts are blocked.".to_string());
    }
    if first.trashed {
        return Err("Drive item is in Trash.".to_string());
    }
    if require_folder && first.mime_type != FOLDER_MIME {
        return Err(format!("Drive item '{target}' is not a folder."));
    }
    if target == root {
        return Ok(());
    }

    let mut queue: Vec<String> = first.parents.clone();
    let mut visited: HashSet<String> = HashSet::new();
    visited.insert(target.to_string());

    let mut depth = 0usize;
    while let Some(parent_id) = queue.pop() {
        depth += 1;
        if depth > MAX_ANCESTRY_DEPTH {
            return Err("Access denied: Drive folder ancestry depth exceeded.".to_string());
        }
        if parent_id == root {
            return Ok(());
        }
        if !visited.insert(parent_id.clone()) {
            continue;
        }
        if let Some(parent_node) = nodes.get(&parent_id) {
            if parent_node.is_shortcut || parent_node.mime_type == SHORTCUT_MIME || parent_node.trashed {
                continue;
            }
            for gp in &parent_node.parents {
                queue.push(gp.clone());
            }
        }
    }

    Err("Access denied: item is outside the selected Google Drive root folder.".to_string())
}

pub fn load_root_folder_from_db(conn: &Connection) -> Result<(Option<String>, Option<String>, Option<String>), String> {
    let row: Option<(Option<String>, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT selected_container_id, selected_container_name, last_error
             FROM sync_cursors WHERE provider = 'google_drive'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| format!("Failed to load Google Drive root config: {e}"))?;

    Ok(row.unwrap_or((None, None, None)))
}

pub fn save_root_folder_in_db(
    conn: &Connection,
    account_email: Option<&str>,
    folder_id: &str,
    folder_name: &str,
) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO sync_cursors (
            provider, account_email, sync_token, last_synced_at, last_error, status, updated_at,
            selected_container_id, selected_container_name
         ) VALUES ('google_drive', ?1, NULL, ?2, NULL, 'idle', ?2, ?3, ?4)
         ON CONFLICT(provider) DO UPDATE SET
            account_email = COALESCE(excluded.account_email, sync_cursors.account_email),
            selected_container_id = excluded.selected_container_id,
            selected_container_name = excluded.selected_container_name,
            last_error = NULL,
            status = 'idle',
            updated_at = excluded.updated_at",
        params![account_email, now, folder_id, folder_name],
    )
    .map_err(|e| format!("Failed to persist Google Drive root folder: {e}"))?;
    Ok(())
}

fn format_drive_api_error(status: reqwest::StatusCode, body: &str, action: &str) -> String {
    let lower = body.to_lowercase();
    if status.as_u16() == 401 {
        return "Google authorization expired or was revoked. Please click Reconnect Google Drive.".to_string();
    }
    if status.as_u16() == 403 {
        if lower.contains("insufficient") || lower.contains("scope") {
            return "Missing Google Drive scope (drive.file). Please click Reconnect Google Drive to authorize Drive access.".to_string();
        }
        if lower.contains("accessnotconfigured") || lower.contains("api has not been used") || lower.contains("disabled") {
            return "Google Drive API is disabled in your Google Cloud project. Enable Google Drive API in Google Cloud Console and retry.".to_string();
        }
        return format!("Google Drive permission denied while {action} ({status}): {body}");
    }
    format!("Google Drive failed while {action} ({status}): {body}")
}

pub async fn get_drive_status(
    db_state: &DbState,
    google_state: &GoogleAuthState,
) -> Result<DriveStatus, String> {
    let mut auth = get_auth_status(google_state);
    let scopes_cached = google_state
        .cache
        .lock()
        .ok()
        .and_then(|c| c.granted_scopes.clone())
        .is_some();

    let mut refresh_err: Option<String> = None;
    if auth.connected && !scopes_cached {
        match refresh_google_access_token(google_state).await {
            Ok(updated) => auth = updated,
            Err(err) => refresh_err = Some(err),
        }
    }

    let has_drive_scope = auth.connected
        && refresh_err.is_none()
        && auth
            .scopes
            .iter()
            .any(|s| s == "https://www.googleapis.com/auth/drive.file");

    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    let (root_folder_id, root_folder_name, last_error) = load_root_folder_from_db(&conn)?;

    Ok(DriveStatus {
        connected: auth.connected,
        has_drive_scope,
        account_email: auth.email,
        root_folder_id,
        root_folder_name,
        last_error: refresh_err.or(last_error).or(auth.error),
    })
}

async fn fetch_drive_node_meta(
    client: &reqwest::Client,
    token: &str,
    file_id: &str,
) -> Result<DriveFileApiMeta, String> {
    let encoded = url::form_urlencoded::byte_serialize(file_id.as_bytes()).collect::<String>();
    let resp = client
        .get(format!("{DRIVE_API_BASE}/files/{encoded}"))
        .bearer_auth(token)
        .query(&[(
            "fields",
            "id,name,mimeType,size,modifiedTime,parents,webViewLink,trashed,shortcutDetails",
        )])
        .send()
        .await
        .map_err(|e| format!("Network error inspecting Drive item '{file_id}': {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!(
            "Google Drive denied or failed metadata lookup ({status}) for '{file_id}': {body}"
        ));
    }

    resp.json::<DriveFileApiMeta>()
        .await
        .map_err(|e| format!("Failed to parse Drive metadata: {e}"))
}

async fn authorize_drive_node(
    client: &reqwest::Client,
    token: &str,
    root_folder_id: &str,
    target_id: &str,
    require_folder: bool,
) -> Result<DriveFileApiMeta, String> {
    let mut nodes: HashMap<String, DriveNodeMeta> = HashMap::new();
    let mut to_fetch = vec![target_id.trim().to_string()];
    let mut target_meta: Option<DriveFileApiMeta> = None;

    for _ in 0..MAX_ANCESTRY_DEPTH {
        let Some(next_id) = to_fetch.pop() else {
            break;
        };
        if nodes.contains_key(&next_id) {
            continue;
        }
        let meta = fetch_drive_node_meta(client, token, &next_id).await?;
        let parents = meta.parents.clone().unwrap_or_default();
        let node = DriveNodeMeta {
            id: meta.id.clone(),
            mime_type: meta.mime_type.clone().unwrap_or_default(),
            parents: parents.clone(),
            trashed: meta.trashed.unwrap_or(false),
            is_shortcut: meta.shortcut_details.is_some()
                || meta.mime_type.as_deref() == Some(SHORTCUT_MIME),
        };
        if next_id == target_id.trim() {
            target_meta = Some(meta);
        }
        nodes.insert(next_id.clone(), node);

        if next_id == root_folder_id {
            break;
        }
        for p in parents {
            if p != root_folder_id && !nodes.contains_key(&p) {
                to_fetch.push(p);
            } else if p == root_folder_id && !nodes.contains_key(&p) {
                // Record root folder stub so ancestry reaches root cleanly
                nodes.insert(
                    root_folder_id.to_string(),
                    DriveNodeMeta {
                        id: root_folder_id.to_string(),
                        mime_type: FOLDER_MIME.to_string(),
                        parents: vec![],
                        trashed: false,
                        is_shortcut: false,
                    },
                );
            }
        }
    }

    verify_item_within_root(root_folder_id, target_id, require_folder, &nodes)?;
    target_meta.ok_or_else(|| "Drive item metadata unavailable.".to_string())
}

fn require_configured_root(db_state: &DbState) -> Result<String, String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    let (root_id, _, _) = load_root_folder_from_db(&conn)?;
    root_id.ok_or_else(|| "Select or create a Google Drive root folder in Drive first.".to_string())
}

pub async fn list_accessible_drive_folders(
    google_state: &GoogleAuthState,
) -> Result<Vec<DriveItem>, String> {
    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    let q = format!("mimeType = '{FOLDER_MIME}' and trashed = false");
    let resp = client
        .get(format!("{DRIVE_API_BASE}/files"))
        .bearer_auth(&token)
        .query(&[
            ("q", q.as_str()),
            ("pageSize", "100"),
            (
                "fields",
                "files(id,name,mimeType,size,modifiedTime,parents,webViewLink)",
            ),
        ])
        .send()
        .await
        .map_err(|e| format!("Network error listing accessible Drive folders: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive error ({status}): {body}"));
    }

    let list: DriveFileListResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Drive folder list: {e}"))?;

    Ok(list
        .files
        .unwrap_or_default()
        .into_iter()
        .map(api_meta_to_drive_item)
        .collect())
}

pub async fn select_drive_root_folder(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    folder_id: String,
) -> Result<DriveStatus, String> {
    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    let meta = fetch_drive_node_meta(&client, &token, &folder_id).await?;
    select_drive_root_folder_verify(&meta)?;
    let name = meta.name.unwrap_or_else(|| "NEXUS Drive".to_string());
    let auth = get_auth_status(google_state);
    {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        save_root_folder_in_db(&conn, auth.email.as_deref(), &meta.id, &name)?;
    }
    get_drive_status(db_state, google_state).await
}

fn select_drive_root_folder_verify(meta: &DriveFileApiMeta) -> Result<(), String> {
    if meta.mime_type.as_deref() != Some(FOLDER_MIME) {
        return Err("Selected Drive item is not a folder.".to_string());
    }
    if meta.trashed.unwrap_or(false) {
        return Err("Cannot select a trashed Drive folder.".to_string());
    }
    Ok(())
}

pub async fn create_drive_root_folder(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    name: String,
) -> Result<DriveStatus, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Folder name cannot be empty.".to_string());
    }
    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    let resp = client
        .post(format!("{DRIVE_API_BASE}/files"))
        .bearer_auth(&token)
        .query(&[("fields", "id,name,mimeType")])
        .json(&json!({
            "name": trimmed,
            "mimeType": FOLDER_MIME,
        }))
        .send()
        .await
        .map_err(|e| format!("Network error creating root Drive folder: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format_drive_api_error(status, &body, "creating root folder"));
    }

    let created: DriveFileApiMeta = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse created Drive folder: {e}"))?;

    // Follow-up verification against Google Drive API before persisting locally
    let verified = fetch_drive_node_meta(&client, &token, &created.id).await?;
    select_drive_root_folder_verify(&verified)?;

    let folder_name = verified
        .name
        .or(created.name)
        .unwrap_or_else(|| trimmed.to_string());
    let auth = get_auth_status(google_state);
    {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        save_root_folder_in_db(&conn, auth.email.as_deref(), &verified.id, &folder_name)?;
    }
    get_drive_status(db_state, google_state).await
}

pub async fn list_drive_folder(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    folder_id: Option<String>,
) -> Result<Vec<DriveItem>, String> {
    let root_id = require_configured_root(db_state)?;
    let target_id = folder_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root_id.clone());

    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    authorize_drive_node(&client, &token, &root_id, &target_id, true).await?;

    let q = format!(
        "'{target_id}' in parents and trashed = false and mimeType != '{SHORTCUT_MIME}'"
    );
    let resp = client
        .get(format!("{DRIVE_API_BASE}/files"))
        .bearer_auth(&token)
        .query(&[
            ("q", q.as_str()),
            ("pageSize", "100"),
            ("orderBy", "folder,name"),
            (
                "fields",
                "files(id,name,mimeType,size,modifiedTime,parents,webViewLink,shortcutDetails)",
            ),
        ])
        .send()
        .await
        .map_err(|e| format!("Network error listing Drive folder: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive error ({status}) listing folder: {body}"));
    }

    let list: DriveFileListResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Drive folder contents: {e}"))?;

    Ok(list
        .files
        .unwrap_or_default()
        .into_iter()
        .filter(|f| f.shortcut_details.is_none())
        .map(api_meta_to_drive_item)
        .collect())
}

pub async fn search_drive_files(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    query: String,
) -> Result<Vec<DriveItem>, String> {
    let root_id = require_configured_root(db_state)?;
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return list_drive_folder(db_state, google_state, Some(root_id)).await;
    }

    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    let escaped = trimmed.replace('\'', "\\'");
    let q = format!(
        "name contains '{escaped}' and trashed = false and mimeType != '{SHORTCUT_MIME}'"
    );

    let resp = client
        .get(format!("{DRIVE_API_BASE}/files"))
        .bearer_auth(&token)
        .query(&[
            ("q", q.as_str()),
            ("pageSize", "50"),
            (
                "fields",
                "files(id,name,mimeType,size,modifiedTime,parents,webViewLink,shortcutDetails)",
            ),
        ])
        .send()
        .await
        .map_err(|e| format!("Network error searching Drive: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive search error ({status}): {body}"));
    }

    let list: DriveFileListResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse Drive search results: {e}"))?;

    let mut allowed = Vec::new();
    for item in list.files.unwrap_or_default() {
        if authorize_drive_node(&client, &token, &root_id, &item.id, false)
            .await
            .is_ok()
        {
            allowed.push(api_meta_to_drive_item(item));
        }
    }
    Ok(allowed)
}

pub async fn read_drive_file(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    file_id: String,
) -> Result<String, String> {
    let root_id = require_configured_root(db_state)?;
    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    let meta = authorize_drive_node(&client, &token, &root_id, &file_id, false).await?;

    if meta.mime_type.as_deref() == Some(FOLDER_MIME) {
        return Err("Cannot read a folder as file text.".to_string());
    }

    let encoded = url::form_urlencoded::byte_serialize(meta.id.as_bytes()).collect::<String>();
    let resp = if meta.mime_type.as_deref() == Some("application/vnd.google-apps.document") {
        client
            .get(format!("{DRIVE_API_BASE}/files/{encoded}/export"))
            .bearer_auth(&token)
            .query(&[("mimeType", "text/plain")])
            .send()
            .await
    } else if meta.mime_type.as_deref() == Some("application/vnd.google-apps.spreadsheet") {
        client
            .get(format!("{DRIVE_API_BASE}/files/{encoded}/export"))
            .bearer_auth(&token)
            .query(&[("mimeType", "text/csv")])
            .send()
            .await
    } else {
        client
            .get(format!("{DRIVE_API_BASE}/files/{encoded}"))
            .bearer_auth(&token)
            .query(&[("alt", "media")])
            .send()
            .await
    }
    .map_err(|e| format!("Network error reading Drive file: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive read failed ({status}): {body}"));
    }

    let text = resp
        .text()
        .await
        .map_err(|e| format!("Failed to read Drive file response body: {e}"))?;
    Ok(text.chars().take(65536).collect())
}

pub async fn create_drive_subfolder(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    parent_folder_id: Option<String>,
    name: String,
) -> Result<DriveItem, String> {
    let root_id = require_configured_root(db_state)?;
    let parent_id = parent_folder_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root_id.clone());
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Folder name cannot be empty.".to_string());
    }

    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    authorize_drive_node(&client, &token, &root_id, &parent_id, true).await?;

    let resp = client
        .post(format!("{DRIVE_API_BASE}/files"))
        .bearer_auth(&token)
        .query(&[(
            "fields",
            "id,name,mimeType,size,modifiedTime,parents,webViewLink",
        )])
        .json(&json!({
            "name": trimmed,
            "mimeType": FOLDER_MIME,
            "parents": [parent_id],
        }))
        .send()
        .await
        .map_err(|e| format!("Network error creating subfolder: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive create folder failed ({status}): {body}"));
    }

    let created: DriveFileApiMeta = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse created subfolder: {e}"))?;
    Ok(api_meta_to_drive_item(created))
}

pub async fn upload_drive_file(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    parent_folder_id: Option<String>,
    name: String,
    mime_type: Option<String>,
    content_base64: String,
) -> Result<DriveItem, String> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    let root_id = require_configured_root(db_state)?;
    let parent_id = parent_folder_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root_id.clone());
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("File name cannot be empty.".to_string());
    }

    let bytes = STANDARD
        .decode(content_base64.trim())
        .map_err(|e| format!("Invalid base64 file content: {e}"))?;

    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    authorize_drive_node(&client, &token, &root_id, &parent_id, true).await?;

    let boundary = format!("nexus_boundary_{}", uuid::Uuid::new_v4().simple());
    let meta_json = json!({
        "name": trimmed,
        "parents": [parent_id],
    })
    .to_string();
    let content_type = mime_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("application/octet-stream");

    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta_json}\r\n--{boundary}\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let resp = client
        .post(format!("{DRIVE_UPLOAD_BASE}/files"))
        .bearer_auth(&token)
        .query(&[
            ("uploadType", "multipart"),
            (
                "fields",
                "id,name,mimeType,size,modifiedTime,parents,webViewLink",
            ),
        ])
        .header(
            "Content-Type",
            format!("multipart/related; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Network error uploading Drive file: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive upload failed ({status}): {text}"));
    }

    let created: DriveFileApiMeta = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse uploaded Drive file: {e}"))?;
    Ok(api_meta_to_drive_item(created))
}

pub async fn rename_drive_item(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    item_id: String,
    new_name: String,
) -> Result<DriveItem, String> {
    let root_id = require_configured_root(db_state)?;
    if item_id.trim() == root_id {
        return Err("Cannot rename the selected root folder from here.".to_string());
    }
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err("New name cannot be empty.".to_string());
    }

    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    authorize_drive_node(&client, &token, &root_id, &item_id, false).await?;

    let encoded = url::form_urlencoded::byte_serialize(item_id.as_bytes()).collect::<String>();
    let resp = client
        .patch(format!("{DRIVE_API_BASE}/files/{encoded}"))
        .bearer_auth(&token)
        .query(&[(
            "fields",
            "id,name,mimeType,size,modifiedTime,parents,webViewLink",
        )])
        .json(&json!({ "name": trimmed }))
        .send()
        .await
        .map_err(|e| format!("Network error renaming Drive item: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive rename failed ({status}): {body}"));
    }

    let updated: DriveFileApiMeta = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse renamed Drive item: {e}"))?;
    Ok(api_meta_to_drive_item(updated))
}

pub async fn move_drive_item(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    item_id: String,
    destination_folder_id: String,
) -> Result<DriveItem, String> {
    let root_id = require_configured_root(db_state)?;
    if item_id.trim() == root_id {
        return Err("Cannot move the selected root folder.".to_string());
    }

    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    // Enforce BOTH source and destination boundaries
    let src_meta = authorize_drive_node(&client, &token, &root_id, &item_id, false).await?;
    authorize_drive_node(&client, &token, &root_id, &destination_folder_id, true).await?;

    let prev_parents = src_meta.parents.unwrap_or_default().join(",");
    let encoded = url::form_urlencoded::byte_serialize(item_id.as_bytes()).collect::<String>();

    let mut req = client
        .patch(format!("{DRIVE_API_BASE}/files/{encoded}"))
        .bearer_auth(&token)
        .query(&[
            ("addParents", destination_folder_id.as_str()),
            (
                "fields",
                "id,name,mimeType,size,modifiedTime,parents,webViewLink",
            ),
        ]);
    if !prev_parents.is_empty() {
        req = req.query(&[("removeParents", prev_parents.as_str())]);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Network error moving Drive item: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive move failed ({status}): {body}"));
    }

    let moved: DriveFileApiMeta = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse moved Drive item: {e}"))?;
    Ok(api_meta_to_drive_item(moved))
}

pub async fn copy_drive_item(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    item_id: String,
    destination_folder_id: String,
) -> Result<DriveItem, String> {
    let root_id = require_configured_root(db_state)?;
    if item_id.trim() == root_id {
        return Err("Cannot copy the selected root folder.".to_string());
    }

    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    let src_meta = authorize_drive_node(&client, &token, &root_id, &item_id, false).await?;
    authorize_drive_node(&client, &token, &root_id, &destination_folder_id, true).await?;

    if src_meta.mime_type.as_deref() == Some(FOLDER_MIME) {
        return Err(
            "Google Drive API does not support copying folders directly. You can use Cut & Paste to move a folder, or copy individual files."
                .to_string(),
        );
    }

    let orig_name = src_meta.name.unwrap_or_else(|| "Untitled".to_string());
    let same_parent = src_meta
        .parents
        .as_deref()
        .map(|ps| ps.iter().any(|p| p == &destination_folder_id))
        .unwrap_or(false);
    let copy_name = if same_parent {
        if let Some((stem, ext)) = orig_name.rsplit_once('.') {
            format!("{stem} (Copy).{ext}")
        } else {
            format!("{orig_name} (Copy)")
        }
    } else {
        orig_name
    };

    let encoded = url::form_urlencoded::byte_serialize(item_id.as_bytes()).collect::<String>();
    let resp = client
        .post(format!("{DRIVE_API_BASE}/files/{encoded}/copy"))
        .bearer_auth(&token)
        .query(&[(
            "fields",
            "id,name,mimeType,size,modifiedTime,parents,webViewLink",
        )])
        .json(&json!({
            "name": copy_name,
            "parents": [destination_folder_id],
        }))
        .send()
        .await
        .map_err(|e| format!("Network error copying Drive item: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive copy failed ({status}): {body}"));
    }

    let copied: DriveFileApiMeta = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse copied Drive item: {e}"))?;
    Ok(api_meta_to_drive_item(copied))
}

pub async fn download_drive_file(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    file_id: String,
) -> Result<DriveDownloadedFile, String> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    let root_id = require_configured_root(db_state)?;
    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    let meta = authorize_drive_node(&client, &token, &root_id, &file_id, false).await?;

    if meta.mime_type.as_deref() == Some(FOLDER_MIME) {
        return Err(
            "Google Drive folders cannot be downloaded directly as a single file. Open the folder to download files inside it."
                .to_string(),
        );
    }

    let encoded = url::form_urlencoded::byte_serialize(meta.id.as_bytes()).collect::<String>();
    let orig_name = meta.name.unwrap_or_else(|| "download".to_string());
    let orig_mime = meta
        .mime_type
        .clone()
        .unwrap_or_else(|| "application/octet-stream".to_string());

    let (resp, out_name, out_mime) =
        if orig_mime == "application/vnd.google-apps.document" {
            let r = client
                .get(format!("{DRIVE_API_BASE}/files/{encoded}/export"))
                .bearer_auth(&token)
                .query(&[("mimeType", "application/pdf")])
                .send()
                .await
                .map_err(|e| format!("Network error downloading Drive file: {e}"))?;
            (r, format!("{orig_name}.pdf"), "application/pdf".to_string())
        } else if orig_mime == "application/vnd.google-apps.spreadsheet" {
            let r = client
                .get(format!("{DRIVE_API_BASE}/files/{encoded}/export"))
                .bearer_auth(&token)
                .query(&[("mimeType", "text/csv")])
                .send()
                .await
                .map_err(|e| format!("Network error downloading Drive file: {e}"))?;
            (r, format!("{orig_name}.csv"), "text/csv".to_string())
        } else {
            let r = client
                .get(format!("{DRIVE_API_BASE}/files/{encoded}"))
                .bearer_auth(&token)
                .query(&[("alt", "media")])
                .send()
                .await
                .map_err(|e| format!("Network error downloading Drive file: {e}"))?;
            (r, orig_name, orig_mime)
        };

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive download failed ({status}): {body}"));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed to read Drive download bytes: {e}"))?;

    Ok(DriveDownloadedFile {
        name: out_name,
        mime_type: out_mime,
        data_base64: STANDARD.encode(&bytes),
    })
}

pub async fn delete_drive_item(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    item_id: String,
) -> Result<(), String> {
    let root_id = require_configured_root(db_state)?;
    if item_id.trim() == root_id {
        return Err("Cannot delete the selected root folder.".to_string());
    }

    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    authorize_drive_node(&client, &token, &root_id, &item_id, false).await?;

    let encoded = url::form_urlencoded::byte_serialize(item_id.as_bytes()).collect::<String>();
    let resp = client
        .patch(format!("{DRIVE_API_BASE}/files/{encoded}"))
        .bearer_auth(&token)
        .json(&json!({ "trashed": true }))
        .send()
        .await
        .map_err(|e| format!("Network error deleting Drive item: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google Drive delete failed ({status}): {body}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::google::oauth::GOOGLE_SCOPES;

    fn make_tree() -> HashMap<String, DriveNodeMeta> {
        let mut m = HashMap::new();
        m.insert(
            "root-1".into(),
            DriveNodeMeta {
                id: "root-1".into(),
                mime_type: FOLDER_MIME.into(),
                parents: vec!["my-drive".into()],
                trashed: false,
                is_shortcut: false,
            },
        );
        m.insert(
            "child-file".into(),
            DriveNodeMeta {
                id: "child-file".into(),
                mime_type: "text/plain".into(),
                parents: vec!["root-1".into()],
                trashed: false,
                is_shortcut: false,
            },
        );
        m.insert(
            "nested-folder".into(),
            DriveNodeMeta {
                id: "nested-folder".into(),
                mime_type: FOLDER_MIME.into(),
                parents: vec!["root-1".into()],
                trashed: false,
                is_shortcut: false,
            },
        );
        m.insert(
            "nested-file".into(),
            DriveNodeMeta {
                id: "nested-file".into(),
                mime_type: "text/markdown".into(),
                parents: vec!["nested-folder".into()],
                trashed: false,
                is_shortcut: false,
            },
        );
        m.insert(
            "outside-folder".into(),
            DriveNodeMeta {
                id: "outside-folder".into(),
                mime_type: FOLDER_MIME.into(),
                parents: vec!["my-drive".into()],
                trashed: false,
                is_shortcut: false,
            },
        );
        m.insert(
            "outside-file".into(),
            DriveNodeMeta {
                id: "outside-file".into(),
                mime_type: "text/plain".into(),
                parents: vec!["outside-folder".into()],
                trashed: false,
                is_shortcut: false,
            },
        );
        m.insert(
            "shortcut-inside".into(),
            DriveNodeMeta {
                id: "shortcut-inside".into(),
                mime_type: SHORTCUT_MIME.into(),
                parents: vec!["root-1".into()],
                trashed: false,
                is_shortcut: true,
            },
        );
        m
    }

    #[test]
    fn test_drive_single_folder_security_boundaries() {
        let tree = make_tree();

        // 1. Root folder access works
        assert!(verify_item_within_root("root-1", "root-1", true, &tree).is_ok());

        // 2. Direct children are accessible
        assert!(verify_item_within_root("root-1", "child-file", false, &tree).is_ok());

        // 3. Nested folder traversal works
        assert!(verify_item_within_root("root-1", "nested-folder", true, &tree).is_ok());

        // 4. Nested files are accessible
        assert!(verify_item_within_root("root-1", "nested-file", false, &tree).is_ok());

        // 5. Outside files are rejected
        assert!(verify_item_within_root("root-1", "outside-file", false, &tree).is_err());

        // 6. Outside folders are rejected (blocks upload/list/move outside root)
        assert!(verify_item_within_root("root-1", "outside-folder", true, &tree).is_err());

        // 7. Unauthorized shortcuts are rejected
        assert!(verify_item_within_root("root-1", "shortcut-inside", false, &tree).is_err());

        // 8. Forged/non-existent frontend IDs are rejected
        assert!(verify_item_within_root("root-1", "forged-id", true, &tree).is_err());
    }

    #[test]
    fn test_oauth_scopes_use_drive_file_and_preserve_calendar_tasks() {
        assert!(GOOGLE_SCOPES.contains(&"https://www.googleapis.com/auth/drive.file"));
        assert!(GOOGLE_SCOPES.contains(&"https://www.googleapis.com/auth/calendar"));
        assert!(GOOGLE_SCOPES.contains(&"https://www.googleapis.com/auth/tasks"));
        assert!(!GOOGLE_SCOPES.contains(&"https://www.googleapis.com/auth/drive"));
    }

    #[test]
    fn test_drive_error_mapping_and_root_persistence() {
        use crate::db::init_connection;

        let scope_err = format_drive_api_error(
            reqwest::StatusCode::FORBIDDEN,
            r#"{"error":{"status":"PERMISSION_DENIED","message":"ACCESS_TOKEN_SCOPE_INSUFFICIENT"}}"#,
            "creating root folder",
        );
        assert!(scope_err.contains("Reconnect Google Drive"));

        let disabled_err = format_drive_api_error(
            reqwest::StatusCode::FORBIDDEN,
            r#"{"error":{"message":"Google Drive API has not been used in project before or it is disabled (accessNotConfigured)"}}"#,
            "creating root folder",
        );
        assert!(disabled_err.contains("disabled"));

        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");
        save_root_folder_in_db(&conn, Some("user@example.com"), "folder-xyz", "NEXUS Workspace")
            .unwrap();
        let (id, name, err) = load_root_folder_from_db(&conn).unwrap();
        assert_eq!(id.as_deref(), Some("folder-xyz"));
        assert_eq!(name.as_deref(), Some("NEXUS Workspace"));
        assert!(err.is_none());
    }
}
