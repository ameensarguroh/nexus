use chrono::Utc;
use rusqlite::{Connection, backup::Backup, params};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::db::{LATEST_SCHEMA_VERSION, repository};
use crate::google::GoogleAuthState;
use crate::google::oauth::get_auth_status;
use crate::models::{
    AiConversation, AiMessage, CalendarEvent, Note, Project, ProjectMilestone, Task, UserProfile,
};

pub const BACKUP_FORMAT_V1: &str = "nexus-backup-v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageStats {
    pub db_size_bytes: u64,
    pub tasks_count: i64,
    pub projects_count: i64,
    pub milestones_count: i64,
    pub notes_count: i64,
    pub events_count: i64,
    pub conversations_count: i64,
    pub messages_count: i64,
    pub indexed_files_count: i64,
    pub google_calendar_connected: bool,
    pub google_tasks_connected: bool,
    pub google_drive_connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusBackupPayload {
    pub format: String,
    pub schema_version: i64,
    pub exported_at: String,
    pub user_profile: Option<UserProfile>,
    pub projects: Vec<Project>,
    pub milestones: Vec<ProjectMilestone>,
    pub tasks: Vec<Task>,
    pub events: Vec<CalendarEvent>,
    pub notes: Vec<Note>,
    pub conversations: Vec<AiConversation>,
    pub messages: Vec<AiMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSummary {
    pub projects_restored: usize,
    pub milestones_restored: usize,
    pub tasks_restored: usize,
    pub events_restored: usize,
    pub notes_restored: usize,
    pub conversations_restored: usize,
    pub messages_restored: usize,
}

pub fn get_storage_stats(
    conn: &Connection,
    db_path: Option<&Path>,
    google_state: Option<&GoogleAuthState>,
) -> Result<StorageStats, String> {
    let db_size_bytes = db_path
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .unwrap_or(0);

    let count_query = |sql: &str| -> i64 {
        conn.query_row(sql, [], |r| r.get::<_, i64>(0))
            .unwrap_or(0)
    };

    let tasks_count = count_query("SELECT COUNT(*) FROM tasks WHERE deleted_at IS NULL");
    let projects_count = count_query("SELECT COUNT(*) FROM projects");
    let milestones_count = count_query("SELECT COUNT(*) FROM project_milestones");
    let notes_count = count_query("SELECT COUNT(*) FROM notes WHERE deleted_at IS NULL");
    let events_count = count_query("SELECT COUNT(*) FROM calendar_events WHERE deleted_at IS NULL");
    let conversations_count = count_query("SELECT COUNT(*) FROM ai_conversations");
    let messages_count = count_query("SELECT COUNT(*) FROM ai_messages");

    let oauth_connected = google_state
        .map(|g| get_auth_status(g).connected)
        .unwrap_or(false);

    let has_cursor = |provider: &str| -> bool {
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_cursors WHERE provider = ?1 AND selected_container_id IS NOT NULL)",
            params![provider],
            |r| r.get::<_, bool>(0),
        )
        .unwrap_or(false)
    };

    Ok(StorageStats {
        db_size_bytes,
        tasks_count,
        projects_count,
        milestones_count,
        notes_count,
        events_count,
        conversations_count,
        messages_count,
        indexed_files_count: 0,
        google_calendar_connected: oauth_connected && has_cursor("google_calendar"),
        google_tasks_connected: oauth_connected && has_cursor("google_tasks"),
        google_drive_connected: oauth_connected && has_cursor("google_drive"),
    })
}

pub fn build_nexus_backup_payload(conn: &Connection) -> Result<NexusBackupPayload, String> {
    let projects = repository::list_projects(conn)?;
    let milestones = repository::list_milestones(conn, None)?;
    let tasks = repository::list_tasks(conn)?;
    let events = repository::list_events(conn)?;
    let notes = repository::list_notes(conn)?;
    let conversations = repository::list_ai_conversations(conn)?;
    let mut messages = Vec::new();
    for conv in &conversations {
        messages.extend(repository::get_ai_messages(conn, &conv.id)?);
    }
    let user_profile = Some(repository::get_user_profile(conn)?);

    Ok(NexusBackupPayload {
        format: BACKUP_FORMAT_V1.to_string(),
        schema_version: LATEST_SCHEMA_VERSION,
        exported_at: Utc::now().to_rfc3339(),
        user_profile,
        projects,
        milestones,
        tasks,
        events,
        notes,
        conversations,
        messages,
    })
}

pub fn create_consistent_sqlite_backup(conn: &Connection, dest_path: &Path) -> Result<(), String> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create backup directory: {e}"))?;
    }
    let mut dst_conn = Connection::open(dest_path)
        .map_err(|e| format!("Failed to open backup destination file: {e}"))?;
    let backup = Backup::new(conn, &mut dst_conn)
        .map_err(|e| format!("Failed to initialize SQLite backup: {e}"))?;
    backup
        .run_to_completion(100, Duration::from_millis(10), None)
        .map_err(|e| format!("SQLite backup failed: {e}"))?;
    Ok(())
}

pub fn validate_nexus_backup_json(raw_json: &str) -> Result<NexusBackupPayload, String> {
    let payload: NexusBackupPayload = serde_json::from_str(raw_json)
        .map_err(|e| format!("Malformed backup JSON: {e}"))?;

    if payload.format != BACKUP_FORMAT_V1 {
        return Err(format!(
            "Unsupported backup format '{}'. Expected '{BACKUP_FORMAT_V1}'.",
            payload.format
        ));
    }
    if payload.schema_version < 1 || payload.schema_version > LATEST_SCHEMA_VERSION {
        return Err(format!(
            "Incompatible backup schema version {} (supported: 1..={LATEST_SCHEMA_VERSION}).",
            payload.schema_version
        ));
    }
    for p in &payload.projects {
        if p.id.trim().is_empty() || p.name.trim().is_empty() {
            return Err("Invalid project record in backup (missing id or name).".to_string());
        }
    }
    for t in &payload.tasks {
        if t.id.trim().is_empty() || t.title.trim().is_empty() {
            return Err("Invalid task record in backup (missing id or title).".to_string());
        }
    }
    for e in &payload.events {
        if e.id.trim().is_empty() || e.title.trim().is_empty() || e.start_at.trim().is_empty() {
            return Err("Invalid event record in backup (missing id, title, or startAt).".to_string());
        }
    }
    for n in &payload.notes {
        if n.id.trim().is_empty() || n.title.trim().is_empty() {
            return Err("Invalid note record in backup (missing id or title).".to_string());
        }
    }
    for c in &payload.conversations {
        if c.id.trim().is_empty() {
            return Err("Invalid conversation record in backup (missing id).".to_string());
        }
    }

    Ok(payload)
}

pub fn restore_nexus_backup_json(conn: &Connection, raw_json: &str) -> Result<RestoreSummary, String> {
    let payload = validate_nexus_backup_json(raw_json)?;

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin restore transaction: {e}"))?;

    // Clear only local user data tables inside transaction (never touches OAuth or sync_cursors containers)
    tx.execute_batch(
        "
        DELETE FROM ai_messages;
        DELETE FROM ai_proposals;
        DELETE FROM ai_conversations;
        DELETE FROM project_milestones;
        DELETE FROM tasks;
        DELETE FROM calendar_events;
        DELETE FROM notes;
        DELETE FROM projects;
        DELETE FROM activity_log;
        DELETE FROM sync_conflicts;
        DELETE FROM user_profile;
        UPDATE sync_cursors SET sync_token = NULL, last_synced_at = NULL, last_error = NULL, status = 'idle';
        ",
    )
    .map_err(|e| format!("Failed to clear existing local tables before restore: {e}"))?;

    if let Some(ref prof) = payload.user_profile {
        tx.execute(
            "INSERT INTO user_profile (
                id, preferred_name, work_context, goals_priorities, interests,
                preferred_language, personal_preferences, additional_context, enabled, updated_at
             ) VALUES ('default', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                prof.preferred_name,
                prof.work_context,
                prof.goals_priorities,
                prof.interests,
                prof.preferred_language,
                prof.personal_preferences,
                prof.additional_context,
                if prof.enabled { 1 } else { 0 },
                prof.updated_at
            ],
        )
        .map_err(|e| format!("Failed to restore user profile: {e}"))?;
    }

    for p in &payload.projects {
        tx.execute(
            "INSERT INTO projects (
                id, name, description, status, priority, start_date, target_deadline,
                color, phase, archived, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                p.id,
                p.name,
                p.description,
                p.status,
                p.priority,
                p.start_date,
                p.target_deadline,
                p.color,
                p.phase,
                if p.archived { 1 } else { 0 },
                p.created_at,
                p.updated_at
            ],
        )
        .map_err(|e| format!("Failed to restore project '{}': {e}", p.name))?;
    }

    for m in &payload.milestones {
        tx.execute(
            "INSERT INTO project_milestones (
                id, project_id, title, completed, due_at, sort_order, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                m.id,
                m.project_id,
                m.title,
                if m.completed { 1 } else { 0 },
                m.due_at,
                m.sort_order,
                m.created_at,
                m.updated_at
            ],
        )
        .map_err(|e| format!("Failed to restore milestone '{}': {e}", m.title))?;
    }

    for t in &payload.tasks {
        tx.execute(
            "INSERT INTO tasks (
                id, project_id, title, description, category, priority, status, due_at,
                completed_at, created_at, updated_at, sync_state
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'pending_push')",
            params![
                t.id,
                t.project_id,
                t.title,
                t.description,
                t.category,
                t.priority,
                t.status,
                t.due_at,
                t.completed_at,
                t.created_at,
                t.updated_at
            ],
        )
        .map_err(|e| format!("Failed to restore task '{}': {e}", t.title))?;
    }

    for e in &payload.events {
        tx.execute(
            "INSERT INTO calendar_events (
                id, title, description, start_at, end_at, location, event_type, project_id,
                created_at, updated_at, sync_state
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'pending_push')",
            params![
                e.id,
                e.title,
                e.description,
                e.start_at,
                e.end_at,
                e.location,
                e.event_type,
                e.project_id,
                e.created_at,
                e.updated_at
            ],
        )
        .map_err(|err| format!("Failed to restore event '{}': {err}", e.title))?;
    }

    for n in &payload.notes {
        tx.execute(
            "INSERT INTO notes (
                id, title, content, folder, pinned, project_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                n.id,
                n.title,
                n.content,
                n.folder,
                if n.pinned { 1 } else { 0 },
                n.project_id,
                n.created_at,
                n.updated_at
            ],
        )
        .map_err(|e| format!("Failed to restore note '{}': {e}", n.title))?;
    }

    for c in &payload.conversations {
        tx.execute(
            "INSERT INTO ai_conversations (id, title, model, pinned, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                c.id,
                c.title,
                c.model,
                if c.pinned { 1 } else { 0 },
                c.created_at,
                c.updated_at
            ],
        )
        .map_err(|e| format!("Failed to restore conversation '{}': {e}", c.title))?;
    }

    for msg in &payload.messages {
        tx.execute(
            "INSERT INTO ai_messages (id, conversation_id, role, content, model, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                msg.id,
                msg.conversation_id,
                msg.role,
                msg.content,
                msg.model,
                msg.created_at
            ],
        )
        .map_err(|e| format!("Failed to restore message: {e}"))?;
    }

    tx.commit()
        .map_err(|e| format!("Failed to commit restore transaction: {e}"))?;

    Ok(RestoreSummary {
        projects_restored: payload.projects.len(),
        milestones_restored: payload.milestones.len(),
        tasks_restored: payload.tasks.len(),
        events_restored: payload.events.len(),
        notes_restored: payload.notes.len(),
        conversations_restored: payload.conversations.len(),
        messages_restored: payload.messages.len(),
    })
}

/// Clears ONLY AI conversations, messages, and proposals, preserving About Me profile and productivity data.
pub fn clear_ai_chat_history(conn: &Connection) -> Result<(usize, usize), String> {
    let convs: i64 = conn
        .query_row("SELECT COUNT(*) FROM ai_conversations", [], |r| r.get(0))
        .unwrap_or(0);
    let msgs: i64 = conn
        .query_row("SELECT COUNT(*) FROM ai_messages", [], |r| r.get(0))
        .unwrap_or(0);

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin clear AI history transaction: {e}"))?;
    tx.execute_batch(
        "
        DELETE FROM ai_messages;
        DELETE FROM ai_proposals;
        DELETE FROM ai_conversations;
        ",
    )
    .map_err(|e| format!("Failed to clear AI chat history: {e}"))?;
    tx.commit()
        .map_err(|e| format!("Failed to commit clear AI chat history: {e}"))?;

    Ok((convs as usize, msgs as usize))
}

/// Performs a full local NEXUS data reset inside a transaction.
/// Requires exact confirmation text `"RESET NEXUS"`.
/// Preserves: schema_migrations, Google OAuth tokens (Windows Credential Manager),
/// and Google Calendar/Tasks/Drive connection container selections (only resets sync cursors).
/// NEVER sends delete requests to Google APIs.
pub fn reset_nexus_local_data(conn: &Connection, confirmation: &str) -> Result<(), String> {
    if confirmation.trim() != "RESET NEXUS" {
        return Err("Confirmation text must be exactly 'RESET NEXUS'.".to_string());
    }

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin local reset transaction: {e}"))?;

    tx.execute_batch(
        "
        DELETE FROM ai_messages;
        DELETE FROM ai_proposals;
        DELETE FROM ai_conversations;
        DELETE FROM project_milestones;
        DELETE FROM tasks;
        DELETE FROM calendar_events;
        DELETE FROM notes;
        DELETE FROM projects;
        DELETE FROM activity_log;
        DELETE FROM sync_conflicts;
        DELETE FROM user_profile;
        UPDATE sync_cursors
        SET sync_token = NULL,
            last_synced_at = NULL,
            last_error = NULL,
            status = 'idle';
        ",
    )
    .map_err(|e| format!("Failed to reset local NEXUS tables: {e}"))?;

    // Note: above execute_batch doesn't bind ?1; update sync_cursors timestamp cleanly:
    tx.execute(
        "UPDATE sync_cursors
         SET sync_token = NULL, last_synced_at = NULL, last_error = NULL, status = 'idle', updated_at = ?1",
        params![Utc::now().to_rfc3339()],
    )
    .map_err(|e| format!("Failed to reset sync cursor timestamps: {e}"))?;

    tx.commit()
        .map_err(|e| format!("Failed to commit local NEXUS reset: {e}"))?;

    Ok(())
}

/// Opens a native Windows Save File dialog via PowerShell STA and returns the selected path,
/// or `Ok(None)` if the user cancelled.
pub fn native_save_file_dialog(default_name: &str, filter: &str) -> Result<Option<String>, String> {
    let escaped_name = default_name.replace('\'', "''");
    let escaped_filter = filter.replace('\'', "''");
    let ps_script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.SaveFileDialog; \
         $d.FileName = '{escaped_name}'; \
         $d.Filter = '{escaped_filter}'; \
         $d.OverwritePrompt = $true; \
         if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.FileName }}"
    );

    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-STA", "-Command", &ps_script])
        .output()
        .map_err(|e| format!("Failed to open Windows Save dialog: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Windows Save dialog failed: {stderr}"));
    }

    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path.is_empty() {
        Ok(None)
    } else {
        Ok(Some(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_connection;
    use crate::google::drive::save_root_folder_in_db;
    use crate::models::{CreateTaskInput, SaveUserProfileInput};

    #[test]
    fn test_export_sqlite_backup_validate_and_restore() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        let task = repository::create_task(
            &conn,
            CreateTaskInput {
                title: "Backup Verified Task".into(),
                description: None,
                category: None,
                priority: None,
                due_at: Some("2026-12-20".into()),
                project_id: None,
            },
        )
        .unwrap();

        repository::save_user_profile(
            &conn,
            SaveUserProfileInput {
                preferred_name: "Alex".into(),
                work_context: "NEXUS".into(),
                goals_priorities: "Test".into(),
                interests: "AI".into(),
                preferred_language: "Hinglish".into(),
                personal_preferences: "Concise".into(),
                additional_context: "".into(),
                enabled: true,
            },
        )
        .unwrap();

        // 1. JSON export contains data and never contains OAuth secrets
        let payload = build_nexus_backup_payload(&conn).unwrap();
        let json_str = serde_json::to_string(&payload).unwrap();
        assert!(!json_str.contains("refresh_token"));
        assert!(!json_str.contains("client_secret"));
        assert!(payload.tasks.iter().any(|t| t.id == task.id));

        // 2. Consistent SQLite backup via Backup API
        let temp_dir = std::env::temp_dir().join(format!("nexus_bak_test_{}", uuid::Uuid::new_v4()));
        let bak_path = temp_dir.join("test-backup.db");
        create_consistent_sqlite_backup(&conn, &bak_path).unwrap();
        let bak_conn = Connection::open(&bak_path).unwrap();
        assert!(repository::get_task(&bak_conn, &task.id).is_ok());
        drop(bak_conn);
        let _ = fs::remove_dir_all(&temp_dir);

        // 3. Backup validation rejects malformed/incompatible payloads
        assert!(validate_nexus_backup_json("{not valid").is_err());
        assert!(validate_nexus_backup_json(r#"{"format":"wrong","schemaVersion":1,"exportedAt":"x","projects":[],"milestones":[],"tasks":[],"events":[],"notes":[],"conversations":[],"messages":[]}"#).is_err());
        assert!(validate_nexus_backup_json(r#"{"format":"nexus-backup-v1","schemaVersion":999,"exportedAt":"x","projects":[],"milestones":[],"tasks":[],"events":[],"notes":[],"conversations":[],"messages":[]}"#).is_err());

        // 4. Failed restore preserves existing database
        assert!(restore_nexus_backup_json(&conn, "{broken").is_err());
        assert!(repository::get_task(&conn, &task.id).is_ok());

        // 5. Valid restore replaces data cleanly
        let empty_payload = NexusBackupPayload {
            format: BACKUP_FORMAT_V1.into(),
            schema_version: LATEST_SCHEMA_VERSION,
            exported_at: Utc::now().to_rfc3339(),
            user_profile: None,
            projects: vec![],
            milestones: vec![],
            tasks: vec![task.clone()],
            events: vec![],
            notes: vec![],
            conversations: vec![],
            messages: vec![],
        };
        let summary =
            restore_nexus_backup_json(&conn, &serde_json::to_string(&empty_payload).unwrap())
                .unwrap();
        assert_eq!(summary.tasks_restored, 1);
        assert!(repository::get_task(&conn, &task.id).is_ok());
    }

    #[test]
    fn test_clear_ai_history_and_full_local_reset_preserve_google_config() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        // Seed user profile, task, AI chat, and Google Drive/Calendar cursor configs
        repository::save_user_profile(
            &conn,
            SaveUserProfileInput {
                preferred_name: "Alex".into(),
                work_context: "Builder".into(),
                goals_priorities: "".into(),
                interests: "".into(),
                preferred_language: "Hinglish".into(),
                personal_preferences: "".into(),
                additional_context: "".into(),
                enabled: true,
            },
        )
        .unwrap();
        let t = repository::create_task(
            &conn,
            CreateTaskInput {
                title: "Keep during chat clear".into(),
                description: None,
                category: None,
                priority: None,
                due_at: None,
                project_id: None,
            },
        )
        .unwrap();
        let conv = repository::create_ai_conversation(&conn, Some("Chat 1"), None).unwrap();
        repository::append_ai_message(&conn, &conv.id, "user", "Hello", None).unwrap();

        save_root_folder_in_db(&conn, Some("user@example.com"), "drive-root-1", "NEXUS Workspace")
            .unwrap();

        // 1. Clear AI chat history leaves profile, tasks, and Google Drive config untouched
        let (convs_del, msgs_del) = clear_ai_chat_history(&conn).unwrap();
        assert_eq!(convs_del, 1);
        assert_eq!(msgs_del, 1);
        assert_eq!(repository::get_user_profile(&conn).unwrap().preferred_name, "Alex");
        assert!(repository::get_task(&conn, &t.id).is_ok());

        // 2. Full local reset rejects wrong confirmation
        assert!(reset_nexus_local_data(&conn, "reset").is_err());
        assert!(repository::get_task(&conn, &t.id).is_ok());

        // 3. Full local reset with "RESET NEXUS" clears local data while preserving Google Drive root config & schema
        reset_nexus_local_data(&conn, "RESET NEXUS").unwrap();
        assert!(repository::list_tasks(&conn).unwrap().is_empty());
        assert!(repository::get_user_profile(&conn).unwrap().preferred_name.is_empty());

        let (drive_root, drive_name, _) = crate::google::drive::load_root_folder_from_db(&conn).unwrap();
        assert_eq!(drive_root.as_deref(), Some("drive-root-1"));
        assert_eq!(drive_name.as_deref(), Some("NEXUS Workspace"));

        let stats = get_storage_stats(&conn, None, None).unwrap();
        assert_eq!(stats.tasks_count, 0);
        assert_eq!(stats.conversations_count, 0);
    }
}
