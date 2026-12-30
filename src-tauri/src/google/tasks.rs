use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use uuid::Uuid;

use crate::db::DbState;
use crate::google::GoogleAuthState;
use crate::google::oauth::{get_auth_status, get_valid_access_token};

const TASKS_API_BASE: &str = "https://tasks.googleapis.com/tasks/v1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GoogleTaskListInfo {
    pub id: String,
    pub title: String,
    pub updated: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TaskSyncConfig {
    pub enabled: bool,
    pub lists: Vec<GoogleTaskListInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSyncStatus {
    pub enabled: bool,
    pub selected_lists: Vec<GoogleTaskListInfo>,
    pub status: String, // "idle" | "syncing" | "error"
    pub last_synced_at: Option<String>,
    pub last_error: Option<String>,
    pub pending_push_count: i64,
    pub conflict_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSyncSummary {
    pub pulled_count: usize,
    pub pushed_count: usize,
    pub deleted_count: usize,
    pub conflict_count: usize,
    pub full_resync: bool,
    pub status: TaskSyncStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConflictItem {
    pub id: String,
    pub entity_type: String,
    pub local_id: String,
    pub remote_id: String,
    pub local_snapshot_json: String,
    pub remote_snapshot_json: String,
    pub detected_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleTaskListsResponse {
    items: Option<Vec<GoogleTaskListItem>>,
    next_page_token: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleTaskListItem {
    id: String,
    title: Option<String>,
    updated: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleTasksListResponse {
    pub items: Option<Vec<GoogleRemoteTask>>,
    pub next_page_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleRemoteTask {
    pub id: String,
    pub etag: Option<String>,
    pub title: Option<String>,
    pub updated: Option<String>,
    pub notes: Option<String>,
    pub status: Option<String>, // "needsAction" | "completed"
    pub due: Option<String>,    // RFC 3339 date-only, e.g. "2026-12-20T00:00:00.000Z"
    pub completed: Option<String>,
    pub deleted: Option<bool>,
    pub hidden: Option<bool>,
}

#[derive(Debug, Clone)]
struct LocalTaskRow {
    id: String,
    title: String,
    description: String,
    category: String,
    priority: String,
    status: String,
    due_at: Option<String>,
    completed_at: Option<String>,
    external_id: Option<String>,
    external_list_id: Option<String>,
    etag: Option<String>,
    remote_updated_at: Option<String>,
    sync_state: String,
    deleted_at: Option<String>,
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))
}

fn parse_task_sync_config(raw: Option<&str>) -> TaskSyncConfig {
    let Some(text) = raw else {
        return TaskSyncConfig::default();
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return TaskSyncConfig::default();
    }
    serde_json::from_str::<TaskSyncConfig>(trimmed).unwrap_or_default()
}

pub fn load_task_sync_status(conn: &Connection) -> Result<TaskSyncStatus, String> {
    let cursor_row: Option<(Option<String>, String, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT selected_container_id, status, last_synced_at, last_error
             FROM sync_cursors WHERE provider = 'google_tasks'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(|e| format!("Failed to load task sync status: {e}"))?;

    let (config, status, last_synced_at, last_error) = match cursor_row {
        Some((raw_cfg, st, last_sync, err)) => {
            (parse_task_sync_config(raw_cfg.as_deref()), st, last_sync, err)
        }
        None => (TaskSyncConfig::default(), "idle".to_string(), None, None),
    };

    let pending_push_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tasks WHERE sync_state IN ('pending_push', 'pending_delete')",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    let conflict_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sync_conflicts WHERE entity_type = 'task' AND resolved_at IS NULL",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    Ok(TaskSyncStatus {
        enabled: config.enabled,
        selected_lists: config.lists,
        status,
        last_synced_at,
        last_error,
        pending_push_count,
        conflict_count,
    })
}

pub fn get_task_sync_status(db_state: &DbState) -> Result<TaskSyncStatus, String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    load_task_sync_status(&conn)
}

pub fn configure_task_sync_conn(
    conn: &Connection,
    account_email: Option<&str>,
    enabled: bool,
    selected_lists: Vec<GoogleTaskListInfo>,
) -> Result<TaskSyncStatus, String> {
    let now = Utc::now().to_rfc3339();
    let config = TaskSyncConfig {
        enabled,
        lists: selected_lists,
    };
    let config_json =
        serde_json::to_string(&config).map_err(|e| format!("Failed to serialize task sync config: {e}"))?;
    let summary_name = if config.lists.is_empty() {
        "No task lists selected".to_string()
    } else {
        config
            .lists
            .iter()
            .map(|l| l.title.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };

    conn.execute(
        "INSERT INTO sync_cursors (
            provider, account_email, sync_token, last_synced_at, last_error, status, updated_at,
            selected_container_id, selected_container_name
         ) VALUES ('google_tasks', ?1, NULL, NULL, NULL, 'idle', ?2, ?3, ?4)
         ON CONFLICT(provider) DO UPDATE SET
            account_email = COALESCE(excluded.account_email, sync_cursors.account_email),
            selected_container_id = excluded.selected_container_id,
            selected_container_name = excluded.selected_container_name,
            last_error = NULL,
            updated_at = excluded.updated_at",
        params![account_email, now, config_json, summary_name],
    )
    .map_err(|e| format!("Failed to save task sync configuration: {e}"))?;

    load_task_sync_status(conn)
}

pub fn configure_task_sync(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    enabled: bool,
    selected_lists: Vec<GoogleTaskListInfo>,
) -> Result<TaskSyncStatus, String> {
    let auth = get_auth_status(google_state);
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    configure_task_sync_conn(&conn, auth.email.as_deref(), enabled, selected_lists)
}

pub async fn list_google_task_lists(
    google_state: &GoogleAuthState,
) -> Result<Vec<GoogleTaskListInfo>, String> {
    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    let mut lists = Vec::new();
    let mut page_token: Option<String> = None;

    loop {
        let mut req = client
            .get(format!("{TASKS_API_BASE}/users/@me/lists"))
            .bearer_auth(&token)
            .query(&[("maxResults", "100")]);
        if let Some(ref pt) = page_token {
            req = req.query(&[("pageToken", pt.as_str())]);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("Network error fetching Google Task lists: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!(
                "Google Tasks returned {status} when listing task lists: {body}"
            ));
        }

        let payload: GoogleTaskListsResponse = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse Google Task lists response: {e}"))?;

        if let Some(items) = payload.items {
            for item in items {
                lists.push(GoogleTaskListInfo {
                    id: item.id,
                    title: item.title.unwrap_or_else(|| "Untitled List".to_string()),
                    updated: item.updated,
                });
            }
        }

        if let Some(next) = payload.next_page_token.filter(|s| !s.is_empty()) {
            page_token = Some(next);
        } else {
            break;
        }
    }

    Ok(lists)
}

/// Merge a Google Tasks date-only string (`YYYY-MM-DDT00:00:00.000Z` or `YYYY-MM-DD`)
/// with an existing local `due_at` so NEXUS's exact due time is preserved whenever the
/// calendar date (`YYYY-MM-DD`) matches.
fn merge_due_date_preserving_time(
    remote_due: Option<&str>,
    existing_local_due: Option<&str>,
) -> Option<String> {
    let remote = remote_due.map(str::trim).filter(|s| !s.is_empty())?;
    let remote_date = remote.get(0..10)?;

    if let Some(local) = existing_local_due.map(str::trim).filter(|s| !s.is_empty()) {
        if local.get(0..10) == Some(remote_date) {
            return Some(local.to_string());
        }
    }
    Some(remote_date.to_string())
}

fn format_due_for_google(due_at: Option<&str>) -> Option<String> {
    let raw = due_at.map(str::trim).filter(|s| !s.is_empty())?;
    let date_part = raw.get(0..10)?;
    Some(format!("{date_part}T00:00:00.000Z"))
}

fn log_sync_activity(conn: &Connection, action_type: &str, entity_id: &str, description: &str) {
    let _ = conn.execute(
        "INSERT INTO activity_logs (id, action_type, entity_type, entity_id, description, created_at)
         VALUES (?1, ?2, 'task', ?3, ?4, ?5)",
        params![
            Uuid::new_v4().to_string(),
            action_type,
            entity_id,
            description,
            Utc::now().to_rfc3339(),
        ],
    );
}

#[derive(Debug, Default)]
pub struct ReconcileTasksResult {
    pub pulled_count: usize,
    pub deleted_count: usize,
    pub conflict_count: usize,
}

fn load_local_task_by_external(
    conn: &Connection,
    list_id: &str,
    external_id: &str,
) -> Result<Option<LocalTaskRow>, String> {
    conn.query_row(
        "SELECT id, title, description, category, priority, status, due_at, completed_at,
                external_id, external_list_id, etag, remote_updated_at, sync_state, deleted_at
         FROM tasks
         WHERE external_list_id = ?1 AND external_id = ?2",
        params![list_id, external_id],
        |row| {
            Ok(LocalTaskRow {
                id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                category: row.get(3)?,
                priority: row.get(4)?,
                status: row.get(5)?,
                due_at: row.get(6)?,
                completed_at: row.get(7)?,
                external_id: row.get(8)?,
                external_list_id: row.get(9)?,
                etag: row.get(10)?,
                remote_updated_at: row.get(11)?,
                sync_state: row.get(12)?,
                deleted_at: row.get(13)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("Failed to query task by external id: {e}"))
}

fn insert_task_conflict(
    conn: &Connection,
    local: &LocalTaskRow,
    remote: &GoogleRemoteTask,
    list_id: &str,
) -> Result<(), String> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM sync_conflicts
             WHERE entity_type = 'task' AND local_id = ?1 AND resolved_at IS NULL",
            params![local.id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed to check existing task conflict: {e}"))?;

    let local_snap = json!({
        "id": local.id,
        "title": local.title,
        "description": local.description,
        "status": local.status,
        "dueAt": local.due_at,
        "priority": local.priority,
        "category": local.category,
        "syncState": local.sync_state,
    });
    let remote_snap = json!({
        "id": remote.id,
        "listId": list_id,
        "title": remote.title,
        "notes": remote.notes,
        "status": remote.status,
        "due": remote.due,
        "completed": remote.completed,
        "deleted": remote.deleted,
        "updated": remote.updated,
        "etag": remote.etag,
    });
    let now = Utc::now().to_rfc3339();

    if let Some(conflict_id) = existing {
        conn.execute(
            "UPDATE sync_conflicts
             SET local_snapshot_json = ?2, remote_snapshot_json = ?3, detected_at = ?4
             WHERE id = ?1",
            params![
                conflict_id,
                local_snap.to_string(),
                remote_snap.to_string(),
                now
            ],
        )
        .map_err(|e| format!("Failed to update task conflict: {e}"))?;
    } else {
        conn.execute(
            "INSERT INTO sync_conflicts (
                id, entity_type, local_id, remote_id, local_snapshot_json, remote_snapshot_json, detected_at
             ) VALUES (?1, 'task', ?2, ?3, ?4, ?5, ?6)",
            params![
                Uuid::new_v4().to_string(),
                local.id,
                remote.id,
                local_snap.to_string(),
                remote_snap.to_string(),
                now
            ],
        )
        .map_err(|e| format!("Failed to insert task conflict: {e}"))?;
    }

    conn.execute(
        "UPDATE tasks SET sync_state = 'conflict', updated_at = ?2 WHERE id = ?1",
        params![local.id, now],
    )
    .map_err(|e| format!("Failed to mark task as conflicted: {e}"))?;

    Ok(())
}

/// Reconciles a batch of remote Google Tasks for `list_id` into SQLite.
/// Preserves NEXUS-local fields (`priority`, `project_id`, `category`, `in_progress`,
/// and `due_at` time-of-day when the date matches).
pub fn reconcile_remote_tasks(
    conn: &Connection,
    list_id: &str,
    items: &[GoogleRemoteTask],
) -> Result<ReconcileTasksResult, String> {
    let mut result = ReconcileTasksResult::default();
    let now = Utc::now().to_rfc3339();

    for remote in items {
        let is_deleted = remote.deleted.unwrap_or(false) || remote.hidden.unwrap_or(false);
        let existing = load_local_task_by_external(conn, list_id, &remote.id)?;

        if is_deleted {
            if let Some(local) = existing {
                if local.deleted_at.is_some() {
                    conn.execute(
                        "UPDATE tasks SET sync_state = 'synced', updated_at = ?2 WHERE id = ?1",
                        params![local.id, now],
                    )
                    .map_err(|e| format!("Failed to finalize deleted task sync state: {e}"))?;
                } else if local.sync_state == "pending_push" {
                    insert_task_conflict(conn, &local, remote, list_id)?;
                    result.conflict_count += 1;
                } else {
                    conn.execute(
                        "UPDATE tasks
                         SET deleted_at = ?2, sync_state = 'synced', etag = COALESCE(?3, etag),
                             remote_updated_at = COALESCE(?4, remote_updated_at), updated_at = ?2
                         WHERE id = ?1",
                        params![local.id, now, remote.etag, remote.updated],
                    )
                    .map_err(|e| format!("Failed to tombstone remotely deleted task: {e}"))?;
                    log_sync_activity(
                        conn,
                        "sync_delete",
                        &local.id,
                        &format!("Soft-deleted task '{}' removed in Google Tasks", local.title),
                    );
                    result.deleted_count += 1;
                }
            }
            continue;
        }

        let remote_title = remote
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("(Untitled Task)")
            .to_string();
        let remote_notes = remote.notes.clone().unwrap_or_default();
        let remote_is_completed = remote.status.as_deref() == Some("completed");

        match existing {
            Some(local) => {
                // Skip if our own push or unchanged remote echo
                let remote_changed = match (&local.etag, &remote.etag) {
                    (Some(le), Some(re)) => le != re,
                    _ => match (&local.remote_updated_at, &remote.updated) {
                        (Some(lu), Some(ru)) => lu != ru,
                        _ => true,
                    },
                };

                if local.sync_state == "pending_push" || local.sync_state == "pending_delete" {
                    if remote_changed {
                        insert_task_conflict(conn, &local, remote, list_id)?;
                        result.conflict_count += 1;
                    }
                    continue;
                }

                // Preserve NEXUS `in_progress` when Google still says `needsAction`
                let next_status = if remote_is_completed {
                    "completed".to_string()
                } else if local.status == "in_progress" {
                    "in_progress".to_string()
                } else {
                    "pending".to_string()
                };

                let next_completed_at = if remote_is_completed {
                    remote
                        .completed
                        .clone()
                        .or_else(|| local.completed_at.clone())
                        .or_else(|| Some(now.clone()))
                } else {
                    None
                };

                let next_due_at =
                    merge_due_date_preserving_time(remote.due.as_deref(), local.due_at.as_deref());

                // Preserve local `priority`, `project_id`, `category`, and clear deleted_at only if re-created
                conn.execute(
                    "UPDATE tasks
                     SET title = ?2,
                         description = ?3,
                         status = ?4,
                         due_at = ?5,
                         completed_at = ?6,
                         etag = ?7,
                         remote_updated_at = ?8,
                         sync_state = 'synced',
                         deleted_at = NULL,
                         updated_at = ?9
                     WHERE id = ?1",
                    params![
                        local.id,
                        remote_title,
                        remote_notes,
                        next_status,
                        next_due_at,
                        next_completed_at,
                        remote.etag,
                        remote.updated,
                        now,
                    ],
                )
                .map_err(|e| format!("Failed to update synced task: {e}"))?;
                result.pulled_count += 1;
            }
            None => {
                let id = Uuid::new_v4().to_string();
                let status = if remote_is_completed {
                    "completed"
                } else {
                    "pending"
                };
                let completed_at = if remote_is_completed {
                    remote.completed.clone().or_else(|| Some(now.clone()))
                } else {
                    None
                };
                let due_at = merge_due_date_preserving_time(remote.due.as_deref(), None);

                conn.execute(
                    "INSERT INTO tasks (
                        id, project_id, title, description, category, priority, status, due_at,
                        completed_at, created_at, updated_at, external_id, external_list_id, etag,
                        remote_updated_at, sync_state, deleted_at
                     ) VALUES (
                        ?1, NULL, ?2, ?3, 'General', 'normal', ?4, ?5,
                        ?6, ?7, ?7, ?8, ?9, ?10,
                        ?11, 'synced', NULL
                     )",
                    params![
                        id,
                        remote_title,
                        remote_notes,
                        status,
                        due_at,
                        completed_at,
                        now,
                        remote.id,
                        list_id,
                        remote.etag,
                        remote.updated,
                    ],
                )
                .map_err(|e| format!("Failed to insert pulled Google Task: {e}"))?;
                log_sync_activity(
                    conn,
                    "sync_pull",
                    &id,
                    &format!("Imported task '{remote_title}' from Google Tasks"),
                );
                result.pulled_count += 1;
            }
        }
    }

    Ok(result)
}

fn load_pending_tasks_for_push(conn: &Connection) -> Result<Vec<LocalTaskRow>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, title, description, category, priority, status, due_at, completed_at,
                    external_id, external_list_id, etag, remote_updated_at, sync_state, deleted_at
             FROM tasks
             WHERE sync_state IN ('pending_push', 'pending_delete')
             ORDER BY updated_at ASC",
        )
        .map_err(|e| format!("Failed to prepare pending tasks query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok(LocalTaskRow {
                id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                category: row.get(3)?,
                priority: row.get(4)?,
                status: row.get(5)?,
                due_at: row.get(6)?,
                completed_at: row.get(7)?,
                external_id: row.get(8)?,
                external_list_id: row.get(9)?,
                etag: row.get(10)?,
                remote_updated_at: row.get(11)?,
                sync_state: row.get(12)?,
                deleted_at: row.get(13)?,
            })
        })
        .map_err(|e| format!("Failed to query pending tasks: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to collect pending tasks: {e}"))
}

fn build_google_task_payload(task: &LocalTaskRow) -> Value {
    let google_status = if task.status == "completed" {
        "completed"
    } else {
        "needsAction"
    };
    let mut body = json!({
        "title": task.title,
        "notes": task.description,
        "status": google_status,
    });
    if let Some(due) = format_due_for_google(task.due_at.as_deref()) {
        body["due"] = Value::String(due);
    } else {
        body["due"] = Value::Null;
    }
    if google_status == "completed" {
        if let Some(ref c) = task.completed_at {
            body["completed"] = Value::String(c.clone());
        }
    } else {
        body["completed"] = Value::Null;
    }
    body
}

pub async fn sync_google_tasks(
    db_state: &DbState,
    google_state: &GoogleAuthState,
) -> Result<TaskSyncSummary, String> {
    // 1. Read config & cursor state
    let (config, updated_min_cursor) = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let row: Option<(Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT selected_container_id, sync_token FROM sync_cursors WHERE provider = 'google_tasks'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| format!("Failed to load task sync cursor: {e}"))?;

        let (cfg_raw, sync_token) = row.unwrap_or((None, None));
        let cfg = parse_task_sync_config(cfg_raw.as_deref());
        if !cfg.enabled {
            return Err("Google Tasks sync is currently disabled in Settings.".to_string());
        }
        if cfg.lists.is_empty() {
            return Err("Select at least one Google Task List before syncing.".to_string());
        }

        conn.execute(
            "UPDATE sync_cursors SET status = 'syncing', last_error = NULL, updated_at = ?1
             WHERE provider = 'google_tasks'",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to mark task sync as syncing: {e}"))?;

        (cfg, sync_token)
    };

    let sync_result = run_google_tasks_sync(db_state, google_state, &config, updated_min_cursor.as_deref()).await;

    match sync_result {
        Ok(summary) => Ok(summary),
        Err(err) => {
            if let Ok(conn) = db_state.0.lock() {
                let _ = conn.execute(
                    "UPDATE sync_cursors SET status = 'error', last_error = ?1, updated_at = ?2
                     WHERE provider = 'google_tasks'",
                    params![err, Utc::now().to_rfc3339()],
                );
            }
            Err(err)
        }
    }
}

async fn run_google_tasks_sync(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    config: &TaskSyncConfig,
    updated_min_cursor: Option<&str>,
) -> Result<TaskSyncSummary, String> {
    let token = get_valid_access_token(google_state).await?;
    let client = http_client()?;
    let sync_started_at = Utc::now().to_rfc3339();
    let full_resync = updated_min_cursor.is_none();

    let mut total_pulled = 0usize;
    let mut total_pushed = 0usize;
    let mut total_deleted = 0usize;
    let mut total_conflicts = 0usize;

    // Step A: Pull from each selected list
    for list in &config.lists {
        let mut page_token: Option<String> = None;
        loop {
            let encoded_list = url::form_urlencoded::byte_serialize(list.id.as_bytes()).collect::<String>();
            let mut req = client
                .get(format!("{TASKS_API_BASE}/lists/{encoded_list}/tasks"))
                .bearer_auth(&token)
                .query(&[
                    ("showCompleted", "true"),
                    ("showHidden", "true"),
                    ("showDeleted", "true"),
                    ("maxResults", "100"),
                ]);
            if let Some(um) = updated_min_cursor {
                req = req.query(&[("updatedMin", um)]);
            }
            if let Some(ref pt) = page_token {
                req = req.query(&[("pageToken", pt.as_str())]);
            }

            let resp = req
                .send()
                .await
                .map_err(|e| format!("Network error pulling tasks from '{}': {e}", list.title))?;

            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(format!(
                    "Google Tasks pull error ({status}) on list '{}': {body}",
                    list.title
                ));
            }

            let payload: GoogleTasksListResponse = resp
                .json()
                .await
                .map_err(|e| format!("Failed to parse Google Tasks response: {e}"))?;

            if let Some(items) = payload.items {
                let conn = db_state
                    .0
                    .lock()
                    .map_err(|_| "Database lock poisoned".to_string())?;
                let rec = reconcile_remote_tasks(&conn, &list.id, &items)?;
                total_pulled += rec.pulled_count;
                total_deleted += rec.deleted_count;
                total_conflicts += rec.conflict_count;
            }

            if let Some(next) = payload.next_page_token.filter(|s| !s.is_empty()) {
                page_token = Some(next);
            } else {
                break;
            }
        }
    }

    // Step B: Push local pending_push and pending_delete tasks
    let pending_tasks = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        load_pending_tasks_for_push(&conn)?
    };

    let default_list_id = config.lists[0].id.clone();
    let selected_ids: Vec<&str> = config.lists.iter().map(|l| l.id.as_str()).collect();

    for task in pending_tasks {
        let target_list_id = task
            .external_list_id
            .clone()
            .unwrap_or_else(|| default_list_id.clone());

        // Never push to an unselected list
        if !selected_ids.contains(&target_list_id.as_str()) {
            continue;
        }
        let encoded_list =
            url::form_urlencoded::byte_serialize(target_list_id.as_bytes()).collect::<String>();

        if task.sync_state == "pending_delete" {
            if let Some(ref ext_id) = task.external_id {
                let encoded_task =
                    url::form_urlencoded::byte_serialize(ext_id.as_bytes()).collect::<String>();
                let resp = client
                    .delete(format!(
                        "{TASKS_API_BASE}/lists/{encoded_list}/tasks/{encoded_task}"
                    ))
                    .bearer_auth(&token)
                    .send()
                    .await
                    .map_err(|e| format!("Network error deleting Google Task: {e}"))?;

                if !resp.status().is_success() && resp.status().as_u16() != 404 && resp.status().as_u16() != 410 {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    return Err(format!("Google Tasks delete failed ({status}): {body}"));
                }
            }
            let conn = db_state
                .0
                .lock()
                .map_err(|_| "Database lock poisoned".to_string())?;
            conn.execute(
                "UPDATE tasks SET sync_state = 'synced', updated_at = ?2 WHERE id = ?1",
                params![task.id, Utc::now().to_rfc3339()],
            )
            .map_err(|e| format!("Failed to mark deleted task synced: {e}"))?;
            total_deleted += 1;
            continue;
        }

        // pending_push
        let payload = build_google_task_payload(&task);
        let resp = if let Some(ref ext_id) = task.external_id {
            let encoded_task =
                url::form_urlencoded::byte_serialize(ext_id.as_bytes()).collect::<String>();
            client
                .patch(format!(
                    "{TASKS_API_BASE}/lists/{encoded_list}/tasks/{encoded_task}"
                ))
                .bearer_auth(&token)
                .json(&payload)
                .send()
                .await
                .map_err(|e| format!("Network error updating Google Task: {e}"))?
        } else {
            client
                .post(format!("{TASKS_API_BASE}/lists/{encoded_list}/tasks"))
                .bearer_auth(&token)
                .json(&payload)
                .send()
                .await
                .map_err(|e| format!("Network error creating Google Task: {e}"))?
        };

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Google Tasks push failed ({status}): {body}"));
        }

        let created: GoogleRemoteTask = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse Google Tasks push response: {e}"))?;

        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "UPDATE tasks
             SET external_id = ?2,
                 external_list_id = ?3,
                 etag = ?4,
                 remote_updated_at = ?5,
                 sync_state = 'synced',
                 updated_at = ?6
             WHERE id = ?1",
            params![
                task.id,
                created.id,
                target_list_id,
                created.etag,
                created.updated,
                Utc::now().to_rfc3339(),
            ],
        )
        .map_err(|e| format!("Failed to update pushed task metadata: {e}"))?;
        total_pushed += 1;
    }

    // Step C: Save incremental cursor & return status
    let status = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE sync_cursors
             SET sync_token = ?1,
                 last_synced_at = ?2,
                 last_error = NULL,
                 status = 'idle',
                 updated_at = ?2
             WHERE provider = 'google_tasks'",
            params![sync_started_at, now],
        )
        .map_err(|e| format!("Failed to save task sync cursor: {e}"))?;

        load_task_sync_status(&conn)?
    };

    Ok(TaskSyncSummary {
        pulled_count: total_pulled,
        pushed_count: total_pushed,
        deleted_count: total_deleted,
        conflict_count: total_conflicts,
        full_resync,
        status,
    })
}

pub fn list_sync_conflicts_conn(conn: &Connection) -> Result<Vec<SyncConflictItem>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, entity_type, local_id, remote_id, local_snapshot_json, remote_snapshot_json, detected_at
             FROM sync_conflicts
             WHERE resolved_at IS NULL
             ORDER BY detected_at DESC",
        )
        .map_err(|e| format!("Failed to prepare sync conflicts query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok(SyncConflictItem {
                id: row.get(0)?,
                entity_type: row.get(1)?,
                local_id: row.get(2)?,
                remote_id: row.get(3)?,
                local_snapshot_json: row.get(4)?,
                remote_snapshot_json: row.get(5)?,
                detected_at: row.get(6)?,
            })
        })
        .map_err(|e| format!("Failed to query sync conflicts: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to collect sync conflicts: {e}"))
}

pub fn list_sync_conflicts(db_state: &DbState) -> Result<Vec<SyncConflictItem>, String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    list_sync_conflicts_conn(&conn)
}

pub fn resolve_sync_conflict_conn(
    conn: &Connection,
    conflict_id: &str,
    resolution: &str,
) -> Result<(), String> {
    if resolution != "keep_local" && resolution != "keep_remote" {
        return Err("Resolution must be 'keep_local' or 'keep_remote'.".to_string());
    }

    let (entity_type, local_id, remote_snapshot_json): (String, String, String) = conn
        .query_row(
            "SELECT entity_type, local_id, remote_snapshot_json
             FROM sync_conflicts
             WHERE id = ?1 AND resolved_at IS NULL",
            params![conflict_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|e| format!("Failed to load conflict record: {e}"))?
        .ok_or_else(|| "Conflict not found or already resolved.".to_string())?;

    let now = Utc::now().to_rfc3339();

    if entity_type == "task" {
        if resolution == "keep_local" {
            conn.execute(
                "UPDATE tasks SET sync_state = 'pending_push', updated_at = ?2 WHERE id = ?1",
                params![local_id, now],
            )
            .map_err(|e| format!("Failed to mark task for local push: {e}"))?;
        } else {
            let remote: GoogleRemoteTask = serde_json::from_str(&remote_snapshot_json)
                .map_err(|e| format!("Invalid remote task snapshot: {e}"))?;
            let is_deleted = remote.deleted.unwrap_or(false) || remote.hidden.unwrap_or(false);
            if is_deleted {
                conn.execute(
                    "UPDATE tasks SET deleted_at = ?2, sync_state = 'synced', updated_at = ?2 WHERE id = ?1",
                    params![local_id, now],
                )
                .map_err(|e| format!("Failed to apply remote task deletion: {e}"))?;
            } else {
                let existing_due: Option<String> = conn
                    .query_row(
                        "SELECT due_at FROM tasks WHERE id = ?1",
                        params![local_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| format!("Failed to read local due_at: {e}"))?
                    .flatten();
                let next_due =
                    merge_due_date_preserving_time(remote.due.as_deref(), existing_due.as_deref());
                let next_status = if remote.status.as_deref() == Some("completed") {
                    "completed"
                } else {
                    "pending"
                };
                let next_completed = if next_status == "completed" {
                    remote.completed.clone().or_else(|| Some(now.clone()))
                } else {
                    None
                };
                let next_title = remote
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("(Untitled Task)");
                let next_notes = remote.notes.unwrap_or_default();

                conn.execute(
                    "UPDATE tasks
                     SET title = ?2, description = ?3, status = ?4, due_at = ?5, completed_at = ?6,
                         etag = ?7, remote_updated_at = ?8, sync_state = 'synced', deleted_at = NULL, updated_at = ?9
                     WHERE id = ?1",
                    params![
                        local_id,
                        next_title,
                        next_notes,
                        next_status,
                        next_due,
                        next_completed,
                        remote.etag,
                        remote.updated,
                        now
                    ],
                )
                .map_err(|e| format!("Failed to apply remote task snapshot: {e}"))?;
            }
        }
    } else if entity_type == "event" {
        if resolution == "keep_local" {
            conn.execute(
                "UPDATE calendar_events SET sync_state = 'pending_push', updated_at = ?2 WHERE id = ?1",
                params![local_id, now],
            )
            .map_err(|e| format!("Failed to mark event for local push: {e}"))?;
        } else {
            let remote: Value = serde_json::from_str(&remote_snapshot_json)
                .map_err(|e| format!("Invalid remote event snapshot: {e}"))?;
            let status_str = remote.get("status").and_then(Value::as_str).unwrap_or("");
            if status_str == "cancelled" {
                conn.execute(
                    "UPDATE calendar_events SET deleted_at = ?2, sync_state = 'synced', updated_at = ?2 WHERE id = ?1",
                    params![local_id, now],
                )
                .map_err(|e| format!("Failed to apply remote event deletion: {e}"))?;
            } else {
                let title = remote
                    .get("summary")
                    .and_then(Value::as_str)
                    .unwrap_or("(Untitled Event)");
                let description = remote
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let location = remote.get("location").and_then(Value::as_str).map(String::from);
                let etag = remote.get("etag").and_then(Value::as_str).map(String::from);
                let updated = remote.get("updated").and_then(Value::as_str).map(String::from);

                conn.execute(
                    "UPDATE calendar_events
                     SET title = ?2, description = ?3, location = ?4, etag = ?5,
                         remote_updated_at = ?6, sync_state = 'synced', deleted_at = NULL, updated_at = ?7
                     WHERE id = ?1",
                    params![local_id, title, description, location, etag, updated, now],
                )
                .map_err(|e| format!("Failed to apply remote event snapshot: {e}"))?;
            }
        }
    }

    conn.execute(
        "UPDATE sync_conflicts SET resolved_at = ?2, resolution = ?3 WHERE id = ?1",
        params![conflict_id, now, resolution],
    )
    .map_err(|e| format!("Failed to mark conflict resolved: {e}"))?;

    Ok(())
}

pub fn resolve_sync_conflict(
    db_state: &DbState,
    conflict_id: &str,
    resolution: &str,
) -> Result<(), String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    resolve_sync_conflict_conn(&conn, conflict_id, resolution)
}
