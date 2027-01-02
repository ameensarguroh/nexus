use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::ai::AiState;
use crate::ai::context::{
    CONVERSATIONAL_SYSTEM_PROMPT, SYSTEM_PROMPT_PREAMBLE, build_relevant_context_snapshot,
    build_user_profile_block,
};
use crate::ai::intent::{
    AiIntent, IntelligenceMode, ResolvedMode, budget_for_mode, classify_complexity,
    classify_intent, is_self_contained_action, missing_reminder_time_clarification,
};
use crate::ai::gemini::{ChatMessage, GeminiClient, GenerationConfig};
use crate::ai::tools::{
    ExecutedAiAction, ToolExecutionOutcome, dispatch_tool_call,
    looks_like_false_action_confirmation, looks_like_raw_tool_syntax, narrow_tools_for_mode,
};
use crate::db::storage::{
    NexusBackupPayload, RestoreSummary, StorageStats, build_nexus_backup_payload,
    clear_ai_chat_history as clear_ai_chat_history_impl, create_consistent_sqlite_backup,
    get_storage_stats as get_storage_stats_impl, native_save_file_dialog,
    reset_nexus_local_data as reset_nexus_local_data_impl, restore_nexus_backup_json,
    validate_nexus_backup_json,
};
use crate::db::{DbState, repository};
use crate::google::GoogleAuthState;
use crate::google::calendar::{
    CalendarSyncStatus, CalendarSyncSummary, GoogleCalendarInfo,
    get_calendar_sync_status as get_cal_sync_status_impl,
    list_google_calendars as list_google_calendars_impl,
    select_google_calendar as select_google_calendar_impl,
    sync_google_calendar as sync_google_calendar_impl,
};
use crate::google::tasks::{
    GoogleTaskListInfo, SyncConflictItem, TaskSyncStatus, TaskSyncSummary,
    configure_task_sync as configure_task_sync_impl,
    get_task_sync_status as get_task_sync_status_impl,
    list_google_task_lists as list_google_task_lists_impl,
    list_sync_conflicts as list_sync_conflicts_impl,
    resolve_sync_conflict as resolve_sync_conflict_impl,
    sync_google_tasks as sync_google_tasks_impl,
};
use crate::google::drive::{
    DriveDownloadedFile, DriveItem, DriveStatus,
    copy_drive_item as copy_drive_item_impl,
    create_drive_root_folder as create_drive_root_folder_impl,
    create_drive_subfolder as create_drive_subfolder_impl,
    delete_drive_item as delete_drive_item_impl,
    download_drive_file as download_drive_file_impl,
    get_drive_status as get_drive_status_impl,
    list_accessible_drive_folders as list_accessible_drive_folders_impl,
    list_drive_folder as list_drive_folder_impl, move_drive_item as move_drive_item_impl,
    read_drive_file as read_drive_file_impl, rename_drive_item as rename_drive_item_impl,
    search_drive_files as search_drive_files_impl,
    select_drive_root_folder as select_drive_root_folder_impl,
    upload_drive_file as upload_drive_file_impl,
};
use crate::google::oauth::{
    GoogleAuthStatus, connect_google_flow, disconnect_google as google_disconnect_impl,
    get_auth_status, refresh_google_access_token,
};
use crate::models::{
    ActivityLogEntry, AiConversation, AiMessage, AiProposal, CalendarEvent, CreateEventInput,
    CreateMilestoneInput, CreateNoteInput, CreateProjectInput, CreateTaskInput,
    DashboardOverview, Note, AiConfig, AiHealth, Project, ProjectMilestone, SaveUserProfileInput,
    SendAiMessageResult, Task, UpdateEventInput, UpdateMilestoneInput, UpdateNoteInput,
    UpdateProjectInput, UpdateTaskInput, UserProfile,
};

// Projects
#[tauri::command]
pub fn list_projects(state: State<'_, DbState>) -> Result<Vec<Project>, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::list_projects(&conn)
}

#[tauri::command]
pub fn create_project(
    state: State<'_, DbState>,
    input: CreateProjectInput,
) -> Result<Project, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::create_project(&conn, input)
}

#[tauri::command]
pub fn update_project(
    state: State<'_, DbState>,
    input: UpdateProjectInput,
) -> Result<Project, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::update_project(&conn, input)
}

#[tauri::command]
pub fn delete_project(state: State<'_, DbState>, id: String) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::delete_project(&conn, &id)
}

// Project Milestones
#[tauri::command]
pub fn list_milestones(
    state: State<'_, DbState>,
    project_id: Option<String>,
) -> Result<Vec<ProjectMilestone>, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::list_milestones(&conn, project_id.as_deref())
}

#[tauri::command]
pub fn create_milestone(
    state: State<'_, DbState>,
    input: CreateMilestoneInput,
) -> Result<ProjectMilestone, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::create_milestone(&conn, input)
}

#[tauri::command]
pub fn update_milestone(
    state: State<'_, DbState>,
    input: UpdateMilestoneInput,
) -> Result<ProjectMilestone, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::update_milestone(&conn, input)
}

#[tauri::command]
pub fn delete_milestone(state: State<'_, DbState>, id: String) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::delete_milestone(&conn, &id)
}

#[tauri::command]
pub fn reorder_milestones(
    state: State<'_, DbState>,
    project_id: String,
    ordered_ids: Vec<String>,
) -> Result<Vec<ProjectMilestone>, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::reorder_milestones(&conn, &project_id, ordered_ids)
}

// Tasks
#[tauri::command]
pub fn list_tasks(state: State<'_, DbState>) -> Result<Vec<Task>, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::list_tasks(&conn)
}

#[tauri::command]
pub fn create_task(state: State<'_, DbState>, input: CreateTaskInput) -> Result<Task, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::create_task(&conn, input)
}

#[tauri::command]
pub fn update_task(state: State<'_, DbState>, input: UpdateTaskInput) -> Result<Task, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::update_task(&conn, input)
}

#[tauri::command]
pub fn delete_task(state: State<'_, DbState>, id: String) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::delete_task(&conn, &id)
}

// Calendar Events
#[tauri::command]
pub fn list_events(state: State<'_, DbState>) -> Result<Vec<CalendarEvent>, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    log::info!("[NEXUS DB] list_events querying db_path={:?}", conn.path());
    repository::list_events(&conn)
}

#[tauri::command]
pub fn create_event(
    state: State<'_, DbState>,
    input: CreateEventInput,
) -> Result<CalendarEvent, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::create_event(&conn, input)
}

#[tauri::command]
pub fn update_event(
    state: State<'_, DbState>,
    input: UpdateEventInput,
) -> Result<CalendarEvent, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::update_event(&conn, input)
}

#[tauri::command]
pub fn delete_event(state: State<'_, DbState>, id: String) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::delete_event(&conn, &id)
}

// Notes
#[tauri::command]
pub fn list_notes(state: State<'_, DbState>) -> Result<Vec<Note>, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::list_notes(&conn)
}

#[tauri::command]
pub fn create_note(state: State<'_, DbState>, input: CreateNoteInput) -> Result<Note, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::create_note(&conn, input)
}

#[tauri::command]
pub fn update_note(state: State<'_, DbState>, input: UpdateNoteInput) -> Result<Note, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::update_note(&conn, input)
}

#[tauri::command]
pub fn delete_note(state: State<'_, DbState>, id: String) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::delete_note(&conn, &id)
}

// Activity & Dashboard
#[tauri::command]
pub fn list_activity(
    state: State<'_, DbState>,
    limit: Option<i64>,
) -> Result<Vec<ActivityLogEntry>, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::list_activity(&conn, limit.unwrap_or(20))
}

#[tauri::command]
pub fn get_dashboard_overview(state: State<'_, DbState>) -> Result<DashboardOverview, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::get_dashboard_overview(&conn)
}

// ============================================================================
// GOOGLE AI STUDIO (GEMINI API + CONTEXT ENGINE + CONVERSATION PERSISTENCE)
// ============================================================================

// ============================================================================
// MULTI-PROVIDER AI (GEMINI, GROQ, OPENAI, OPENROUTER)
// ============================================================================

#[tauri::command]
pub fn list_provider_configs() -> Vec<crate::ai::providers::ProviderConfigInfo> {
    crate::ai::providers::list_provider_configs()
}

#[tauri::command]
pub async fn save_provider_api_key(
    provider: String,
    api_key: String,
) -> Result<Vec<String>, String> {
    let meta = crate::ai::providers::provider_meta(&provider)
        .ok_or_else(|| format!("Unsupported AI provider: {provider}"))?;
    let trimmed = api_key.trim().to_string();
    if trimmed.is_empty() {
        return Err("API key cannot be empty.".into());
    }
    let models = if meta.id == "gemini" {
        let client = GeminiClient::new(&trimmed)?;
        let health = client.check_health(meta.default_model, meta.default_model).await;
        if !health.reachable {
            return Err(health.error.unwrap_or_else(|| "Invalid Gemini API key.".into()));
        }
        health.available_models
    } else {
        let client = crate::ai::openai_compat::OpenAiCompatClient::new(
            meta.id,
            meta.base_url,
            &trimmed,
        )?;
        client.list_models().await?
    };
    crate::ai::providers::save_provider_key(meta.id, &trimmed)?;
    Ok(models)
}

#[tauri::command]
pub fn clear_provider_api_key(provider: String) -> Result<(), String> {
    crate::ai::providers::delete_provider_key(&provider)
}

#[tauri::command]
pub async fn get_all_available_models() -> Vec<crate::ai::providers::AvailableModelOption> {
    let mut all = Vec::new();
    for meta in crate::ai::providers::PROVIDERS {
        let Some(key) = crate::ai::providers::load_provider_key(meta.id) else {
            continue;
        };
        let models = if meta.id == "gemini" {
            if let Ok(client) = GeminiClient::new(&key) {
                let h = client.check_health(meta.default_model, meta.default_model).await;
                if !h.available_models.is_empty() {
                    h.available_models
                } else {
                    vec![meta.default_model.to_string()]
                }
            } else {
                vec![meta.default_model.to_string()]
            }
        } else if let Ok(client) = crate::ai::openai_compat::OpenAiCompatClient::new(
            meta.id,
            meta.base_url,
            &key,
        ) {
            client
                .list_models()
                .await
                .unwrap_or_else(|_| vec![meta.default_model.to_string()])
        } else {
            vec![meta.default_model.to_string()]
        };

        for m in models {
            all.push(crate::ai::providers::AvailableModelOption {
                provider: meta.id.to_string(),
                provider_label: meta.label.to_string(),
                spec: crate::ai::providers::format_model_spec(meta.id, &m),
                model_id: m,
            });
        }
    }
    all
}

#[tauri::command]
pub fn get_rate_limits(
    db_state: State<'_, DbState>,
    ai_state: State<'_, AiState>,
) -> Result<Vec<crate::ai::providers::ProviderRateLimit>, String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    Ok(ai_state.rate_limits.snapshot(&conn))
}

#[tauri::command]
pub fn get_ai_config(db_state: State<'_, DbState>) -> Result<AiConfig, String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    Ok(crate::ai::gemini::build_ai_config(&conn))
}

#[tauri::command]
pub async fn save_gemini_api_key(
    db_state: State<'_, DbState>,
    api_key: String,
) -> Result<AiHealth, String> {
    let trimmed = api_key.trim().to_string();
    if trimmed.is_empty() {
        return Err("API key cannot be empty.".into());
    }
    let (fast_model, deep_model) = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        crate::ai::gemini::load_model_settings(&conn)
    };
    let client = GeminiClient::new(&trimmed)?;
    let health = client.check_health(&fast_model, &deep_model).await;
    if !health.reachable && health.error.as_deref().unwrap_or("").to_lowercase().contains("rejected") {
        return Err(health.error.unwrap_or_else(|| "Invalid API key.".into()));
    }
    if !health.reachable && health.error.as_deref().unwrap_or("").to_lowercase().contains("invalid") {
        return Err(health.error.unwrap_or_else(|| "Invalid API key.".into()));
    }
    crate::ai::gemini::save_api_key(&trimmed)?;
    Ok(health)
}

#[tauri::command]
pub fn clear_gemini_api_key() -> Result<(), String> {
    crate::ai::gemini::delete_api_key()
}

#[tauri::command]
pub fn save_ai_models(
    db_state: State<'_, DbState>,
    fast_model: String,
    deep_model: String,
) -> Result<AiConfig, String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    crate::ai::gemini::save_model_settings(&conn, &fast_model, &deep_model)?;
    Ok(crate::ai::gemini::build_ai_config(&conn))
}

#[tauri::command]
pub async fn check_ai_health(
    db_state: State<'_, DbState>,
    model: Option<String>,
) -> Result<AiHealth, String> {
    let (fast_model, deep_model) = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        crate::ai::gemini::load_model_settings(&conn)
    };
    let target_model = model
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| fast_model.clone());
    let key = crate::ai::gemini::load_api_key().unwrap_or_default();
    let client = GeminiClient::new(&key)?;
    Ok(client.check_health(&target_model, &deep_model).await)
}

#[tauri::command]
pub fn list_ai_conversations(state: State<'_, DbState>) -> Result<Vec<AiConversation>, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::list_ai_conversations(&conn)
}

#[tauri::command]
pub fn create_ai_conversation(
    state: State<'_, DbState>,
    ai_state: State<'_, AiState>,
    title: Option<String>,
    model: Option<String>,
) -> Result<AiConversation, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    let selected_model = model.unwrap_or_else(|| ai_state.default_model.clone());
    repository::create_ai_conversation(&conn, title.as_deref(), Some(&selected_model))
}

#[tauri::command]
pub fn get_ai_messages(
    state: State<'_, DbState>,
    conversation_id: String,
) -> Result<Vec<AiMessage>, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::get_ai_messages(&conn, &conversation_id)
}

#[tauri::command]
pub fn delete_ai_conversation(state: State<'_, DbState>, id: String) -> Result<(), String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::delete_ai_conversation(&conn, &id)
}

#[tauri::command]
pub fn rename_ai_conversation(
    state: State<'_, DbState>,
    id: String,
    title: String,
) -> Result<AiConversation, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::rename_ai_conversation(&conn, &id, &title)
}

#[tauri::command]
pub fn pin_ai_conversation(
    state: State<'_, DbState>,
    id: String,
    pinned: bool,
) -> Result<AiConversation, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::pin_ai_conversation(&conn, &id, pinned)
}

#[tauri::command]
pub fn search_ai_conversations(
    state: State<'_, DbState>,
    query: String,
) -> Result<Vec<AiConversation>, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::search_ai_conversations(&conn, &query)
}

#[tauri::command]
pub fn cancel_ai_request(
    ai_state: State<'_, AiState>,
    conversation_id: Option<String>,
) -> bool {
    ai_state.cancel_request(conversation_id.as_deref())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AiStreamChunk {
    conversation_id: String,
    delta: String,
}

pub fn append_user_message_deduped(
    conn: &rusqlite::Connection,
    conversation_id: &str,
    content: &str,
    history_before: &[AiMessage],
) -> Result<AiMessage, String> {
    if let Some(last) = history_before.last() {
        if last.role == "user" && last.content == content {
            if let Ok(prev_ts) = chrono::DateTime::parse_from_rfc3339(&last.created_at) {
                let age_secs = (chrono::Utc::now() - prev_ts.with_timezone(&chrono::Utc)).num_seconds();
                if (0..=120).contains(&age_secs) {
                    return Ok(last.clone());
                }
            }
        }
    }
    repository::append_ai_message(conn, conversation_id, "user", content, None)
}

async fn dispatch_drive_tool(
    db_state: &DbState,
    google_state: &GoogleAuthState,
    tool_name: &str,
    args: &serde_json::Value,
) -> String {
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    match tool_name {
        "drive_list_folder" => {
            let folder_id = args
                .get("folderId")
                .and_then(|v| v.as_str())
                .map(String::from);
            match list_drive_folder_impl(db_state, google_state, folder_id).await {
                Ok(items) => serde_json::to_string(&items).unwrap_or_else(|e| format!("JSON error: {e}")),
                Err(e) => format!("Drive error: {e}"),
            }
        }
        "drive_search_files" => {
            let query = args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match search_drive_files_impl(db_state, google_state, query).await {
                Ok(items) => serde_json::to_string(&items).unwrap_or_else(|e| format!("JSON error: {e}")),
                Err(e) => format!("Drive error: {e}"),
            }
        }
        "drive_read_file" => {
            let file_id = args
                .get("fileId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match read_drive_file_impl(db_state, google_state, file_id).await {
                Ok(text) => text,
                Err(e) => format!("Drive error: {e}"),
            }
        }
        "drive_create_folder" => {
            let parent_id = args
                .get("parentFolderId")
                .and_then(|v| v.as_str())
                .map(String::from);
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match create_drive_subfolder_impl(db_state, google_state, parent_id, name).await {
                Ok(item) => format!("Created folder '{}' (id: {})", item.name, item.id),
                Err(e) => format!("Drive error: {e}"),
            }
        }
        "drive_upload_file" => {
            let parent_id = args
                .get("parentFolderId")
                .and_then(|v| v.as_str())
                .map(String::from);
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let b64 = STANDARD.encode(content.as_bytes());
            match upload_drive_file_impl(
                db_state,
                google_state,
                parent_id,
                name,
                Some("text/plain".to_string()),
                b64,
            )
            .await
            {
                Ok(item) => format!("Uploaded '{}' (id: {})", item.name, item.id),
                Err(e) => format!("Drive error: {e}"),
            }
        }
        "drive_rename_file" => {
            let item_id = args
                .get("itemId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let new_name = args
                .get("newName")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match rename_drive_item_impl(db_state, google_state, item_id, new_name).await {
                Ok(item) => format!("Renamed to '{}' (id: {})", item.name, item.id),
                Err(e) => format!("Drive error: {e}"),
            }
        }
        "drive_move_item" => {
            let item_id = args
                .get("itemId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let dest_id = args
                .get("destinationFolderId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match move_drive_item_impl(db_state, google_state, item_id, dest_id).await {
                Ok(item) => format!("Moved '{}' (id: {})", item.name, item.id),
                Err(e) => format!("Drive error: {e}"),
            }
        }
        "drive_delete_item" => {
            let item_id = args
                .get("itemId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            match delete_drive_item_impl(db_state, google_state, item_id).await {
                Ok(()) => "Moved item to Google Drive Trash.".to_string(),
                Err(e) => format!("Drive error: {e}"),
            }
        }
        _ => format!("Unknown Drive tool '{tool_name}'"),
    }
}

fn build_recent_cross_chat_context(
    conn: &rusqlite::Connection,
    current_conv_id: &str,
) -> Option<String> {
    let mut stmt = conn
        .prepare(
            "SELECT m.role, m.content, COALESCE(c.title, 'Chat')
             FROM ai_messages m
             JOIN ai_conversations c ON c.id = m.conversation_id
             WHERE m.conversation_id != ?1 AND m.role IN ('user', 'assistant')
             ORDER BY m.created_at DESC
             LIMIT 16",
        )
        .ok()?;
    let rows: Vec<(String, String, String)> = stmt
        .query_map(rusqlite::params![current_conv_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .ok()?
        .filter_map(Result::ok)
        .collect();
    if rows.is_empty() {
        return None;
    }
    let mut lines = vec![
        "[RECENT CONTEXT FROM USER'S OTHER CHATS — use this to remember facts like user's name, preferences, and ongoing work across conversations]".to_string(),
    ];
    let mut total_chars = 0usize;
    for (role, content, title) in rows.into_iter().rev() {
        let snippet: String = content.trim().chars().take(180).collect();
        if snippet.is_empty() {
            continue;
        }
        let line = format!("- [{title}] {role}: {snippet}");
        total_chars += line.len();
        if total_chars > 2000 {
            break;
        }
        lines.push(line);
    }
    if lines.len() <= 1 {
        None
    } else {
        Some(lines.join("\n"))
    }
}

#[tauri::command]
pub async fn send_ai_message(
    app: AppHandle,
    db_state: State<'_, DbState>,
    ai_state: State<'_, AiState>,
    google_state: State<'_, GoogleAuthState>,
    conversation_id: Option<String>,
    content: String,
    model: Option<String>,
    regenerate: Option<bool>,
    intelligence_mode: Option<String>,
    operation_id: Option<String>,
    parent_message_id: Option<String>,
) -> Result<SendAiMessageResult, String> {
    let is_regenerate = regenerate.unwrap_or(false);
    let trimmed = content.trim().to_string();
    if trimmed.is_empty() && !is_regenerate {
        return Err("Message cannot be empty".into());
    }
    let requested_mode = IntelligenceMode::parse(intelligence_mode.as_deref());
    let google_connected = get_auth_status(&google_state).connected;

    let (
        conv,
        user_msg,
        mut chat_messages,
        mut attach_tools,
        resolved_mode,
        budget,
        classify_ms,
        context_ms,
        early_clarification,
        deterministic_action_outcome,
    ) = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;

        let conv = match conversation_id {
            Some(ref id) if !id.trim().is_empty() => repository::get_ai_conversation(&conn, id)?,
            _ => {
                let auto_title: String = trimmed.chars().take(48).collect();
                let chosen_model = model
                    .clone()
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or_else(|| ai_state.default_model.clone());
                repository::create_ai_conversation(&conn, Some(&auto_title), Some(&chosen_model))?
            }
        };

        let mut history_before = repository::get_ai_messages(&conn, &conv.id)?;
        let (user_msg, effective_prompt, history_for_model) = if is_regenerate {
            if matches!(history_before.last(), Some(m) if m.role == "assistant") {
                history_before.pop();
            }
            let existing_user = history_before
                .iter()
                .rev()
                .find(|m| m.role == "user")
                .cloned()
                .ok_or_else(|| "No user message found to regenerate.".to_string())?;
            let prompt_text = existing_user.content.clone();
            (existing_user, prompt_text, history_before)
        } else {
            let inserted = if let Some(ref pid) = parent_message_id {
                repository::append_ai_message_with_parent(
                    &conn,
                    &conv.id,
                    "user",
                    &trimmed,
                    None,
                    Some(pid.as_str()),
                )?
            } else {
                append_user_message_deduped(&conn, &conv.id, &trimmed, &history_before)?
            };
            let updated_hist = repository::get_ai_messages(&conn, &conv.id)?;
            (inserted, trimmed.clone(), updated_hist)
        };

        let history_without_current = if history_for_model.len() > 1 {
            &history_for_model[..history_for_model.len() - 1]
        } else {
            &[]
        };
        let cls_started = std::time::Instant::now();
        let intent = classify_intent(&effective_prompt, history_without_current);
        let resolved_mode =
            classify_complexity(&effective_prompt, intent, history_without_current, requested_mode);
        let budget = budget_for_mode(resolved_mode);
        let classify_ms = cls_started.elapsed().as_millis() as i64;

        let ctx_started = std::time::Instant::now();
        let pre_request_id = uuid::Uuid::new_v4().to_string();
        if let Some(action_outcome) = crate::ai::action_engine::try_execute_deterministic_action(
            &conn,
            &effective_prompt,
            history_without_current,
            &conv.id,
            &pre_request_id,
            operation_id.as_deref(),
            google_connected,
            google_connected,
        )? {
            let assistant_msg = if is_regenerate {
                repository::replace_or_append_trailing_assistant_message(
                    &conn,
                    &conv.id,
                    &action_outcome.reply,
                    None,
                )?
            } else {
                repository::append_ai_message(
                    &conn,
                    &conv.id,
                    "assistant",
                    &action_outcome.reply,
                    None,
                )?
            };
            let context_ms = ctx_started.elapsed().as_millis() as i64;
            log::info!(
                "[NEXUS AI] req={} intent=ActionRequest stage={} classify_ms={} exec_ms={} actions={}",
                pre_request_id,
                action_outcome.diagnostics_stage,
                classify_ms,
                context_ms,
                action_outcome.executed_actions.len()
            );
            (
                conv,
                user_msg,
                Vec::new(),
                intent,
                resolved_mode,
                budget,
                classify_ms,
                context_ms,
                Some(assistant_msg),
                Some(action_outcome),
            )
        } else if let Some(mem_cmd_reply) =
            crate::ai::memory::try_handle_memory_command(&conn, &effective_prompt, &conv.id)?
        {
            let assistant_msg = if is_regenerate {
                repository::replace_or_append_trailing_assistant_message(
                    &conn,
                    &conv.id,
                    &mem_cmd_reply,
                    None,
                )?
            } else {
                repository::append_ai_message(
                    &conn,
                    &conv.id,
                    "assistant",
                    &mem_cmd_reply,
                    None,
                )?
            };
            let context_ms = ctx_started.elapsed().as_millis() as i64;
            (
                conv,
                user_msg,
                Vec::new(),
                intent,
                resolved_mode,
                budget,
                classify_ms,
                context_ms,
                Some(assistant_msg),
                None,
            )
        } else if let Some(mem_query_reply) =
            crate::ai::memory::try_answer_memory_query(&conn, &effective_prompt)?
        {
            let assistant_msg = if is_regenerate {
                repository::replace_or_append_trailing_assistant_message(
                    &conn,
                    &conv.id,
                    &mem_query_reply,
                    None,
                )?
            } else {
                repository::append_ai_message(
                    &conn,
                    &conv.id,
                    "assistant",
                    &mem_query_reply,
                    None,
                )?
            };
            let context_ms = ctx_started.elapsed().as_millis() as i64;
            (
                conv,
                user_msg,
                Vec::new(),
                intent,
                resolved_mode,
                budget,
                classify_ms,
                context_ms,
                Some(assistant_msg),
                None,
            )
        } else if let Some(deterministic_reply) =
            crate::ai::deterministic::try_deterministic_reply_with_history(
                &conn,
                &effective_prompt,
                history_without_current,
                resolved_mode,
            )?
        {
            let assistant_msg = if is_regenerate {
                repository::replace_or_append_trailing_assistant_message(
                    &conn,
                    &conv.id,
                    &deterministic_reply,
                    None,
                )?
            } else {
                repository::append_ai_message(
                    &conn,
                    &conv.id,
                    "assistant",
                    &deterministic_reply,
                    None,
                )?
            };
            let context_ms = ctx_started.elapsed().as_millis() as i64;
            (
                conv,
                user_msg,
                Vec::new(),
                intent,
                resolved_mode,
                budget,
                classify_ms,
                context_ms,
                Some(assistant_msg),
                None,
            )
        } else if intent == AiIntent::ActionRequest {
            if let Some(clarification) = missing_reminder_time_clarification(&effective_prompt) {
                let assistant_msg = if is_regenerate {
                    repository::replace_or_append_trailing_assistant_message(
                        &conn,
                        &conv.id,
                        &clarification,
                        None,
                    )?
                } else {
                    repository::append_ai_message(
                        &conn,
                        &conv.id,
                        "assistant",
                        &clarification,
                        None,
                    )?
                };
                let context_ms = ctx_started.elapsed().as_millis() as i64;
                (
                    conv,
                    user_msg,
                    Vec::new(),
                    intent,
                    resolved_mode,
                    budget,
                    classify_ms,
                    context_ms,
                    Some(assistant_msg),
                    None,
                )
            } else {
                let context_block = build_relevant_context_snapshot(
                    &conn,
                    resolved_mode,
                    intent,
                    &effective_prompt,
                    history_without_current,
                )?;
                let mut system_content = if context_block.is_empty() {
                    SYSTEM_PROMPT_PREAMBLE.to_string()
                } else {
                    format!("{SYSTEM_PROMPT_PREAMBLE}\n\n{context_block}")
                };
                if let Some(profile_block) = build_user_profile_block(&conn)? {
                    system_content.push_str("\n\n");
                    system_content.push_str(&profile_block);
                }
                if let Some(mem_block) =
                    crate::ai::memory::build_relevant_memory_block(&conn, &effective_prompt)?
                {
                    system_content.push_str("\n\n");
                    system_content.push_str(&mem_block);
                }
                if let Some(cross_chat) = build_recent_cross_chat_context(&conn, &conv.id) {
                    system_content.push_str("\n\n");
                    system_content.push_str(&cross_chat);
                }
                if crate::finance::is_finance_query(&effective_prompt) {
                    if let Ok(fin_block) = crate::finance::build_ai_finance_context(&conn) {
                        system_content.push_str("\n\n");
                        system_content.push_str(&fin_block);
                    }
                }
                let mut msgs = vec![ChatMessage {
                    role: "system".into(),
                    content: system_content,
                    tool_calls: None,
                    tool_name: None,
                }];
                if is_self_contained_action(&effective_prompt) {
                    msgs.push(ChatMessage {
                        role: user_msg.role.clone(),
                        content: user_msg.content.clone(),
                        tool_calls: None,
                        tool_name: None,
                    });
                } else {
                    let start_idx = history_for_model.len().saturating_sub(budget.history_limit);
                    for m in &history_for_model[start_idx..] {
                        msgs.push(ChatMessage {
                            role: m.role.clone(),
                            content: m.content.clone(),
                            tool_calls: None,
                            tool_name: None,
                        });
                    }
                }
                let context_ms = ctx_started.elapsed().as_millis() as i64;
                (
                    conv,
                    user_msg,
                    msgs,
                    intent,
                    resolved_mode,
                    budget,
                    classify_ms,
                    context_ms,
                    None,
                    None,
                )
            }
        } else {
            let context_block = build_relevant_context_snapshot(
                &conn,
                resolved_mode,
                intent,
                &effective_prompt,
                history_without_current,
            )?;
            let mut system_content = match intent {
                AiIntent::GeneralConversation => {
                    if context_block.is_empty() {
                        CONVERSATIONAL_SYSTEM_PROMPT.to_string()
                    } else {
                        format!("{CONVERSATIONAL_SYSTEM_PROMPT}\n\n{context_block}")
                    }
                }
                AiIntent::ProductivityQuery | AiIntent::ActionRequest => {
                    format!("{SYSTEM_PROMPT_PREAMBLE}\n\n{context_block}")
                }
            };
            if let Some(profile_block) = build_user_profile_block(&conn)? {
                system_content.push_str("\n\n");
                system_content.push_str(&profile_block);
            }
            if let Some(mem_block) =
                crate::ai::memory::build_relevant_memory_block(&conn, &effective_prompt)?
            {
                system_content.push_str("\n\n");
                system_content.push_str(&mem_block);
            }
            if let Some(cross_chat) = build_recent_cross_chat_context(&conn, &conv.id) {
                system_content.push_str("\n\n");
                system_content.push_str(&cross_chat);
            }
            if crate::finance::is_finance_query(&effective_prompt) {
                if let Ok(fin_block) = crate::finance::build_ai_finance_context(&conn) {
                    system_content.push_str("\n\n");
                    system_content.push_str(&fin_block);
                }
            }

            let start_idx = history_for_model.len().saturating_sub(budget.history_limit);
            if start_idx > 0 {
                let older_summary: Vec<String> = history_for_model[..start_idx]
                    .iter()
                    .rev()
                    .take(4)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .map(|m| {
                        let snippet: String = m.content.trim().chars().take(90).collect();
                        format!("- {}: {}", m.role, snippet)
                    })
                    .collect();
                if !older_summary.is_empty() {
                    system_content.push_str("\n\n[EARLIER CONVERSATION SUMMARY]\n");
                    system_content.push_str(&older_summary.join("\n"));
                }
            }

            let mut msgs = vec![ChatMessage {
                role: "system".into(),
                content: system_content,
                tool_calls: None,
                tool_name: None,
            }];

            for m in &history_for_model[start_idx..] {
                msgs.push(ChatMessage {
                    role: m.role.clone(),
                    content: m.content.clone(),
                    tool_calls: None,
                    tool_name: None,
                });
            }

            let context_ms = ctx_started.elapsed().as_millis() as i64;
            (
                conv,
                user_msg,
                msgs,
                intent,
                resolved_mode,
                budget,
                classify_ms,
                context_ms,
                None,
                None,
            )
        }
    };

    if let Some(assistant_msg) = early_clarification {
        let mut executed = Vec::new();
        if let Some(outcome) = deterministic_action_outcome {
            executed = outcome.executed_actions;
            if outcome.needs_google_calendar_sync || outcome.needs_google_tasks_sync {
                let app_handle = app.clone();
                let sync_cal = outcome.needs_google_calendar_sync;
                let sync_tasks = outcome.needs_google_tasks_sync;
                let actions_for_bg = executed.clone();
                tauri::async_runtime::spawn(async move {
                    let db_st = app_handle.state::<DbState>();
                    let g_st = app_handle.state::<GoogleAuthState>();
                    if sync_cal {
                        let res = sync_google_calendar_impl(&db_st, &g_st).await;
                        if let Ok(conn) = db_st.0.lock() {
                            for a in &actions_for_bg {
                                if a.entity_type == "event" && !a.entity_id.is_empty() {
                                    let _ = repository::update_ai_operation_sync_status(
                                        &conn,
                                        "event",
                                        &a.entity_id,
                                        if res.is_ok() { "synced" } else { "failed" },
                                        res.as_ref().err().map(|e| e.as_str()),
                                    );
                                }
                            }
                        }
                    }
                    if sync_tasks {
                        let res = sync_google_tasks_impl(&db_st, &g_st).await;
                        if let Ok(conn) = db_st.0.lock() {
                            for a in &actions_for_bg {
                                if a.entity_type == "task" && !a.entity_id.is_empty() {
                                    let _ = repository::update_ai_operation_sync_status(
                                        &conn,
                                        "task",
                                        &a.entity_id,
                                        if res.is_ok() { "synced" } else { "failed" },
                                        res.as_ref().err().map(|e| e.as_str()),
                                    );
                                }
                            }
                        }
                    }
                    let _ = app_handle.emit("nexus-data-changed", true);
                });
            }
        }
        return Ok(SendAiMessageResult {
            conversation: conv,
            user_message: user_msg,
            assistant_message: assistant_msg,
            proposals: Vec::new(),
            executed_actions: executed,
            resolved_mode: Some(resolved_mode.as_str().to_string()),
        });
    }

    let (configured_fast_model, configured_deep_model) = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        crate::ai::gemini::load_model_settings(&conn)
    };
    let requested_model = model
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty());
    let desired_spec = match requested_model {
        Some(m) => m,
        None => match resolved_mode {
            ResolvedMode::Quick | ResolvedMode::Balanced => configured_fast_model.clone(),
            ResolvedMode::Deep => configured_deep_model.clone(),
        },
    };
    let (provider_id, raw_model_id) = crate::ai::providers::parse_model_spec(&desired_spec);
    let provider_meta = crate::ai::providers::provider_meta(provider_id)
        .unwrap_or(&crate::ai::providers::PROVIDERS[0]);
    let provider_model_id = if provider_id == "gemini" {
        crate::ai::gemini::normalize_model_id(&raw_model_id)
    } else {
        raw_model_id
    };
    let active_model = crate::ai::providers::format_model_spec(provider_id, &provider_model_id);

    let request_id = uuid::Uuid::new_v4().to_string();
    let req_started = std::time::Instant::now();
    let mut cancel_rx = ai_state.begin_request(&conv.id);
    let Some(api_key) = crate::ai::providers::load_provider_key(provider_id) else {
        ai_state.finish_request(&conv.id);
        return Err(format!(
            "{} API key not configured. Open Settings to add your key.",
            provider_meta.label
        ));
    };
    let scope_text = chat_messages
        .iter()
        .filter(|m| m.role == "user")
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let action_tools = narrow_tools_for_mode(resolved_mode, AiIntent::ActionRequest, &scope_text);
    let read_only_tools =
        narrow_tools_for_mode(resolved_mode, AiIntent::ProductivityQuery, &scope_text);
    let mut created_proposals: Vec<AiProposal> = Vec::new();
    let mut executed_actions: Vec<ExecutedAiAction> = Vec::new();
    let mut final_reply = String::new();
    let mut empty_retry_used = false;
    let mut retry_count: i64 = 0;
    let mut total_tool_exec_ms: i64 = 0;
    let mut seen_tool_calls: std::collections::HashSet<String> = std::collections::HashSet::new();
    let max_rounds = budget.max_tool_rounds;

    for round in 0..max_rounds {
        let is_final_round = round + 1 >= max_rounds;
        let round_tools = if is_final_round {
            None
        } else {
            match attach_tools {
                AiIntent::GeneralConversation => None,
                AiIntent::ProductivityQuery => Some(read_only_tools.as_slice()),
                AiIntent::ActionRequest => Some(action_tools.as_slice()),
            }
        };
        let gen_cfg = GenerationConfig {
            num_ctx: budget.num_ctx,
            num_predict: if round_tools.is_some() {
                budget.tool_num_predict
            } else {
                budget.chat_num_predict
            },
            think: Some(resolved_mode == ResolvedMode::Deep),
            temperature: budget.temperature,
            timeout_secs: budget.timeout_secs.max(60),
        };
        let conv_id_for_stream = conv.id.clone();
        let attempt_started = std::time::Instant::now();
        let turn_res = if provider_id == "gemini" {
            let client = GeminiClient::new(&api_key)
                .map_err(|e| {
                    ai_state.finish_request(&conv.id);
                    e
                })?;
            client
                .chat_with_tools_stream_configured_detailed(
                    &provider_model_id,
                    &chat_messages,
                    round_tools,
                    gen_cfg,
                    &mut cancel_rx,
                    |delta| {
                        let _ = app.emit(
                            "ai-stream-chunk",
                            AiStreamChunk {
                                conversation_id: conv_id_for_stream.clone(),
                                delta: delta.to_string(),
                            },
                        );
                    },
                )
                .await
        } else {
            let client = crate::ai::openai_compat::OpenAiCompatClient::new(
                provider_id,
                provider_meta.base_url,
                &api_key,
            )
            .map_err(|e| {
                ai_state.finish_request(&conv.id);
                e
            })?;
            client
                .chat_with_tools_stream_configured_detailed(
                    &provider_model_id,
                    &chat_messages,
                    round_tools,
                    gen_cfg,
                    &ai_state.rate_limits,
                    &mut cancel_rx,
                    |delta| {
                        let _ = app.emit(
                            "ai-stream-chunk",
                            AiStreamChunk {
                                conversation_id: conv_id_for_stream.clone(),
                                delta: delta.to_string(),
                            },
                        );
                    },
                )
                .await
        };
        let attempt_ms = attempt_started.elapsed().as_millis() as i64;

        let turn = match turn_res {
            Ok(t) => {
                if let Ok(conn) = db_state.0.lock() {
                    let metrics = crate::ai::usage::AiUsageMetrics {
                        intelligence_mode: resolved_mode.as_str().to_string(),
                        classify_ms,
                        context_ms,
                        ttft_ms: t.ttft_ms,
                        tool_exec_ms: total_tool_exec_ms,
                        retry_count,
                        thinking_tokens: t.thinking_tokens,
                        tool_call_count: t.tool_calls.len() as i64,
                        failure_reason: None,
                    };
                    let _ = crate::ai::usage::record_ai_usage_full(
                        &conn,
                        &request_id,
                        Some(&conv.id),
                        (round as i64) + 1,
                        &active_model,
                        t.prompt_tokens,
                        t.completion_tokens,
                        "success",
                        attempt_ms,
                        &metrics,
                        chrono::Utc::now(),
                    );
                }
                t
            }
            Err(call_err) => {
                let e = call_err.message;
                let is_empty_or_len = e.contains("without returning any content or tool calls")
                    || e.contains("reached the token limit while reasoning")
                    || e.contains("produced internal reasoning instead of a final reply");
                let err_status = if e.to_lowercase().contains("cancel") {
                    "cancelled"
                } else if is_empty_or_len {
                    "empty"
                } else {
                    "failed"
                };
                let failure_detail = match call_err.done_reason {
                    Some(ref dr) => format!("{e} [done_reason={dr}]"),
                    None => e.clone(),
                };
                if let Ok(conn) = db_state.0.lock() {
                    let metrics = crate::ai::usage::AiUsageMetrics {
                        intelligence_mode: resolved_mode.as_str().to_string(),
                        classify_ms,
                        context_ms,
                        ttft_ms: None,
                        tool_exec_ms: total_tool_exec_ms,
                        retry_count,
                        thinking_tokens: call_err.thinking_tokens,
                        tool_call_count: 0,
                        failure_reason: Some(failure_detail),
                    };
                    let _ = crate::ai::usage::record_ai_usage_full(
                        &conn,
                        &request_id,
                        Some(&conv.id),
                        (round as i64) + 1,
                        &active_model,
                        call_err.prompt_tokens,
                        call_err.completion_tokens,
                        err_status,
                        attempt_ms,
                        &metrics,
                        chrono::Utc::now(),
                    );
                }
                let is_token_limit = e.contains("reached the token limit while reasoning");
                if is_empty_or_len
                    && !is_token_limit
                    && !empty_retry_used
                    && executed_actions.is_empty()
                    && created_proposals.is_empty()
                    && !is_final_round
                {
                    empty_retry_used = true;
                    retry_count += 1;
                    log::warn!(
                        "[NEXUS AI] req={} mode={} model={} round={} empty/length response; performing 1 controlled retry",
                        request_id,
                        resolved_mode.as_str(),
                        active_model,
                        round
                    );
                    chat_messages.push(ChatMessage {
                        role: "user".into(),
                        content: "Give a concise, direct final reply to the user now, or call the single required tool if an action is requested.".into(),
                        tool_calls: None,
                        tool_name: None,
                    });
                    continue;
                }
                log::warn!(
                    "[NEXUS AI] req={} mode={} model={} duration_ms={} status=failed err={}",
                    request_id,
                    resolved_mode.as_str(),
                    active_model,
                    req_started.elapsed().as_millis(),
                    e
                );
                ai_state.finish_request(&conv.id);
                return Err(e);
            }
        };

        if turn.tool_calls.is_empty() {
            if attach_tools == AiIntent::ActionRequest && looks_like_raw_tool_syntax(&turn.content)
            {
                if !is_final_round {
                    retry_count += 1;
                    chat_messages.push(ChatMessage {
                        role: "assistant".into(),
                        content: turn.content.clone(),
                        tool_calls: None,
                        tool_name: None,
                    });
                    chat_messages.push(ChatMessage {
                        role: "user".into(),
                        content: "Do not print function call syntax as text. Invoke the registered function tool calls directly now."
                            .into(),
                        tool_calls: None,
                        tool_name: None,
                    });
                    continue;
                }
                ai_state.finish_request(&conv.id);
                return Err(
                    "NEXUS could not execute the action because the model printed raw tool syntax instead of a structured tool call. No changes were saved."
                        .into(),
                );
            }
            if executed_actions.is_empty()
                && created_proposals.is_empty()
                && looks_like_false_action_confirmation(&turn.content)
            {
                if !is_final_round {
                    retry_count += 1;
                    if attach_tools == AiIntent::ProductivityQuery {
                        attach_tools = AiIntent::ActionRequest;
                    }
                    chat_messages.push(ChatMessage {
                        role: "assistant".into(),
                        content: turn.content.clone(),
                        tool_calls: None,
                        tool_name: None,
                    });
                    chat_messages.push(ChatMessage {
                        role: "user".into(),
                        content: "CRITICAL: No database tool was executed, so NOTHING was created or saved yet. Either invoke the registered tool (create_task, create_event, etc.) with verified arguments, OR if time/details are missing, ask the user ONLY for the missing detail without claiming anything was saved."
                            .into(),
                        tool_calls: None,
                        tool_name: None,
                    });
                    continue;
                }
                final_reply = "I haven't saved any new task or calendar event yet because no verified database change was executed. Please confirm the exact date and time you want me to use, and I'll save and verify it right away.".to_string();
                break;
            }
            final_reply = turn.content;
            break;
        }

        chat_messages.push(ChatMessage {
            role: "assistant".into(),
            content: turn.content.clone(),
            tool_calls: Some(turn.tool_calls.clone()),
            tool_name: None,
        });

        let tool_round_started = std::time::Instant::now();
        let mut duplicate_loop_detected = false;
        for tc in &turn.tool_calls {
            let tool_name = tc.function.name.as_str();
            let call_sig = format!(
                "{}:{}",
                tool_name,
                serde_json::to_string(&tc.function.arguments).unwrap_or_default()
            );
            if !seen_tool_calls.insert(call_sig) {
                duplicate_loop_detected = true;
                chat_messages.push(ChatMessage {
                    role: "tool".into(),
                    content: "Duplicate tool call skipped: you already received this exact result above. Do not call this tool again; provide your concise final answer to the user now.".into(),
                    tool_calls: None,
                    tool_name: Some(tool_name.to_string()),
                });
                continue;
            }
            let tool_output = if tool_name.starts_with("drive_") {
                dispatch_drive_tool(&db_state, &google_state, tool_name, &tc.function.arguments)
                    .await
            } else {
                let conn = db_state
                    .0
                    .lock()
                    .map_err(|_| "Database lock poisoned".to_string())?;
                log::info!(
                    "[NEXUS DB] AI tool '{}' executing on db_path={:?}",
                    tool_name,
                    conn.path()
                );
                match dispatch_tool_call(
                    &conn,
                    &conv.id,
                    tool_name,
                    tc.function.arguments.clone(),
                ) {
                    Ok(ToolExecutionOutcome::ReadOnlyResult(json_str)) => json_str,
                    Ok(ToolExecutionOutcome::ActionExecuted(executed)) => {
                        let msg = format!("Action completed in NEXUS: {}", executed.summary);
                        executed_actions.push(executed);
                        msg
                    }
                    Ok(ToolExecutionOutcome::ProposalCreated(proposal)) => {
                        let msg = format!(
                            "Proposal '{}' queued for user approval (status: pending): {}",
                            proposal.id, proposal.summary
                        );
                        created_proposals.push(proposal);
                        msg
                    }
                    Err(err) => format!("Tool error: {err}"),
                }
            };

            chat_messages.push(ChatMessage {
                role: "tool".into(),
                content: tool_output,
                tool_calls: None,
                tool_name: Some(tool_name.to_string()),
            });
        }
        total_tool_exec_ms += tool_round_started.elapsed().as_millis() as i64;
        if duplicate_loop_detected && is_final_round {
            break;
        }
    }

    ai_state.finish_request(&conv.id);

    // Trigger automatic Google sync only when local tasks/events were actually mutated (not duplicate_prevented)
    let needs_cal_sync = executed_actions.iter().any(|a| {
        a.sync_target.as_deref() == Some("google_calendar")
            && a.action_type != "duplicate_prevented"
    });
    let needs_task_sync = executed_actions.iter().any(|a| {
        a.sync_target.as_deref() == Some("google_tasks")
            && a.action_type != "duplicate_prevented"
    });

    if needs_cal_sync || needs_task_sync {
        for a in &mut executed_actions {
            if (needs_cal_sync && a.sync_target.as_deref() == Some("google_calendar"))
                || (needs_task_sync && a.sync_target.as_deref() == Some("google_tasks"))
            {
                a.sync_status = Some("pending".into());
            }
        }
        let app_handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let db_st = app_handle.state::<DbState>();
            let g_st = app_handle.state::<GoogleAuthState>();
            if needs_cal_sync {
                let _ = sync_google_calendar_impl(&db_st, &g_st).await;
            }
            if needs_task_sync {
                let _ = sync_google_tasks_impl(&db_st, &g_st).await;
            }
            let _ = app_handle.emit("nexus-data-changed", true);
        });
    }

    if final_reply.trim().is_empty() {
        if !executed_actions.is_empty() {
            let summaries: Vec<&str> = executed_actions.iter().map(|a| a.summary.as_str()).collect();
            final_reply = format!("Done: {}.", summaries.join("; "));
        } else if !created_proposals.is_empty() {
            final_reply = format!(
                "I've prepared {} action proposal(s) for your review in the Approval Centre.",
                created_proposals.len()
            );
        } else {
            return Err("Gemini returned an empty response.".into());
        }
    }

    let assistant_msg = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        if is_regenerate {
            repository::replace_or_append_trailing_assistant_message(
                &conn,
                &conv.id,
                &final_reply,
                Some(&active_model),
            )?
        } else {
            repository::append_ai_message(
                &conn,
                &conv.id,
                "assistant",
                &final_reply,
                Some(&active_model),
            )?
        }
    };

    Ok(SendAiMessageResult {
        conversation: conv,
        user_message: user_msg,
        assistant_message: assistant_msg,
        proposals: created_proposals,
        executed_actions,
        resolved_mode: Some(resolved_mode.as_str().to_string()),
    })
}

#[tauri::command]
pub async fn undo_soft_delete(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    entity_type: String,
    id: String,
) -> Result<String, String> {
    let title = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        match entity_type.as_str() {
            "task" => repository::restore_task(&conn, &id)?.title,
            "event" => repository::restore_event(&conn, &id)?.title,
            "note" => repository::restore_note(&conn, &id)?.title,
            _ => return Err(format!("Unsupported entity type for undo: {entity_type}")),
        }
    };

    if entity_type == "task" {
        let _ = sync_google_tasks_impl(&db_state, &google_state).await;
    } else if entity_type == "event" {
        let _ = sync_google_calendar_impl(&db_state, &google_state).await;
    }

    Ok(title)
}

#[tauri::command]
pub async fn get_drive_status(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
) -> Result<DriveStatus, String> {
    get_drive_status_impl(&db_state, &google_state).await
}

#[tauri::command]
pub async fn list_accessible_drive_folders(
    google_state: State<'_, GoogleAuthState>,
) -> Result<Vec<DriveItem>, String> {
    list_accessible_drive_folders_impl(&google_state).await
}

#[tauri::command]
pub async fn select_drive_root_folder(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    folder_id: String,
) -> Result<DriveStatus, String> {
    select_drive_root_folder_impl(&db_state, &google_state, folder_id).await
}

#[tauri::command]
pub async fn create_drive_root_folder(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    name: String,
) -> Result<DriveStatus, String> {
    create_drive_root_folder_impl(&db_state, &google_state, name).await
}

#[tauri::command]
pub async fn list_drive_folder(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    folder_id: Option<String>,
) -> Result<Vec<DriveItem>, String> {
    list_drive_folder_impl(&db_state, &google_state, folder_id).await
}

#[tauri::command]
pub async fn search_drive_files(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    query: String,
) -> Result<Vec<DriveItem>, String> {
    search_drive_files_impl(&db_state, &google_state, query).await
}

#[tauri::command]
pub async fn read_drive_file(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    file_id: String,
) -> Result<String, String> {
    read_drive_file_impl(&db_state, &google_state, file_id).await
}

#[tauri::command]
pub async fn create_drive_subfolder(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    parent_folder_id: Option<String>,
    name: String,
) -> Result<DriveItem, String> {
    create_drive_subfolder_impl(&db_state, &google_state, parent_folder_id, name).await
}

#[tauri::command]
pub async fn upload_drive_file(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    parent_folder_id: Option<String>,
    name: String,
    mime_type: Option<String>,
    content_base64: String,
) -> Result<DriveItem, String> {
    upload_drive_file_impl(
        &db_state,
        &google_state,
        parent_folder_id,
        name,
        mime_type,
        content_base64,
    )
    .await
}

#[tauri::command]
pub async fn rename_drive_item(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    item_id: String,
    new_name: String,
) -> Result<DriveItem, String> {
    rename_drive_item_impl(&db_state, &google_state, item_id, new_name).await
}

#[tauri::command]
pub async fn move_drive_item(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    item_id: String,
    destination_folder_id: String,
) -> Result<DriveItem, String> {
    move_drive_item_impl(&db_state, &google_state, item_id, destination_folder_id).await
}

#[tauri::command]
pub async fn copy_drive_item(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    item_id: String,
    destination_folder_id: String,
) -> Result<DriveItem, String> {
    copy_drive_item_impl(&db_state, &google_state, item_id, destination_folder_id).await
}

#[tauri::command]
pub async fn download_drive_file(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    file_id: String,
) -> Result<DriveDownloadedFile, String> {
    download_drive_file_impl(&db_state, &google_state, file_id).await
}

#[tauri::command]
pub async fn delete_drive_item(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    item_id: String,
) -> Result<(), String> {
    delete_drive_item_impl(&db_state, &google_state, item_id).await
}

#[tauri::command]
pub fn get_user_profile(db_state: State<'_, DbState>) -> Result<UserProfile, String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    repository::get_user_profile(&conn)
}

#[tauri::command]
pub fn save_user_profile(
    db_state: State<'_, DbState>,
    input: SaveUserProfileInput,
) -> Result<UserProfile, String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    repository::save_user_profile(&conn, input)
}

#[tauri::command]
pub fn clear_user_profile(db_state: State<'_, DbState>) -> Result<UserProfile, String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    repository::clear_user_profile(&conn)
}

#[tauri::command]
pub fn get_storage_stats(
    app: AppHandle,
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
) -> Result<StorageStats, String> {
    let db_path = app.path().app_data_dir().ok().map(|d| d.join("nexus.db"));
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    get_storage_stats_impl(&conn, db_path.as_deref(), Some(&google_state))
}

#[tauri::command]
pub fn export_nexus_json_dialog(db_state: State<'_, DbState>) -> Result<Option<String>, String> {
    let json_text = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let payload = build_nexus_backup_payload(&conn)?;
        serde_json::to_string_pretty(&payload)
            .map_err(|e| format!("Failed to serialize export JSON: {e}"))?
    };

    let Some(path) = native_save_file_dialog(
        "nexus-backup.json",
        "NEXUS JSON Backup (*.json)|*.json|All Files (*.*)|*.*",
    )?
    else {
        return Ok(None);
    };

    std::fs::write(&path, json_text)
        .map_err(|e| format!("Failed to write export file '{path}': {e}"))?;
    Ok(Some(path))
}

#[tauri::command]
pub fn create_sqlite_backup_dialog(db_state: State<'_, DbState>) -> Result<Option<String>, String> {
    let Some(path) = native_save_file_dialog(
        "nexus-backup.db",
        "SQLite Database Backup (*.db)|*.db|All Files (*.*)|*.*",
    )?
    else {
        return Ok(None);
    };

    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    create_consistent_sqlite_backup(&conn, std::path::Path::new(&path))?;
    Ok(Some(path))
}

#[tauri::command]
pub fn validate_nexus_backup(raw_json: String) -> Result<NexusBackupPayload, String> {
    validate_nexus_backup_json(&raw_json)
}

#[tauri::command]
pub fn restore_nexus_backup(
    db_state: State<'_, DbState>,
    raw_json: String,
) -> Result<RestoreSummary, String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    restore_nexus_backup_json(&conn, &raw_json)
}

#[tauri::command]
pub fn clear_ai_chat_history(db_state: State<'_, DbState>) -> Result<(usize, usize), String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    clear_ai_chat_history_impl(&conn)
}

#[tauri::command]
pub fn reset_nexus_local_data(
    db_state: State<'_, DbState>,
    confirmation: String,
) -> Result<(), String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    reset_nexus_local_data_impl(&conn, &confirmation)
}

#[tauri::command]
pub fn list_ai_proposals(
    state: State<'_, DbState>,
    status: Option<String>,
) -> Result<Vec<AiProposal>, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::list_ai_proposals(&conn, status.as_deref())
}

#[tauri::command]
pub fn get_ai_proposal(state: State<'_, DbState>, id: String) -> Result<AiProposal, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::get_ai_proposal(&conn, &id)
}

#[tauri::command]
pub fn approve_ai_proposal(state: State<'_, DbState>, id: String) -> Result<AiProposal, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::approve_ai_proposal(&conn, &id)
}

#[tauri::command]
pub fn reject_ai_proposal(state: State<'_, DbState>, id: String) -> Result<AiProposal, String> {
    let conn = state.0.lock().map_err(|_| "Database lock poisoned".to_string())?;
    repository::reject_ai_proposal(&conn, &id)
}

// ============================================================================
// GOOGLE OAUTH (MILESTONE 3B-2)
// ============================================================================

#[tauri::command]
pub async fn connect_google(
    google_state: State<'_, GoogleAuthState>,
) -> Result<GoogleAuthStatus, String> {
    connect_google_flow(&google_state).await
}

#[tauri::command]
pub fn get_google_auth_status(
    google_state: State<'_, GoogleAuthState>,
) -> GoogleAuthStatus {
    get_auth_status(&google_state)
}

#[tauri::command]
pub fn disconnect_google(
    google_state: State<'_, GoogleAuthState>,
) -> Result<GoogleAuthStatus, String> {
    google_disconnect_impl(&google_state)
}

#[tauri::command]
pub async fn refresh_google_auth(
    google_state: State<'_, GoogleAuthState>,
) -> Result<GoogleAuthStatus, String> {
    refresh_google_access_token(&google_state).await
}

// ============================================================================
// GOOGLE CALENDAR SYNC (MILESTONE 3B-3)
// ============================================================================

#[tauri::command]
pub async fn list_google_calendars(
    google_state: State<'_, GoogleAuthState>,
) -> Result<Vec<GoogleCalendarInfo>, String> {
    list_google_calendars_impl(&google_state).await
}

#[tauri::command]
pub fn select_google_calendar(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    calendar_id: String,
    calendar_name: String,
) -> Result<CalendarSyncStatus, String> {
    let account_email = get_auth_status(&google_state).email;
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    select_google_calendar_impl(&conn, &calendar_id, &calendar_name, account_email.as_deref())
}

#[tauri::command]
pub fn get_calendar_sync_status(
    db_state: State<'_, DbState>,
) -> Result<CalendarSyncStatus, String> {
    let conn = db_state
        .0
        .lock()
        .map_err(|_| "Database lock poisoned".to_string())?;
    get_cal_sync_status_impl(&conn)
}

#[tauri::command]
pub async fn sync_google_calendar(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
) -> Result<CalendarSyncSummary, String> {
    sync_google_calendar_impl(&db_state, &google_state).await
}

#[tauri::command]
pub async fn list_google_task_lists(
    google_state: State<'_, GoogleAuthState>,
) -> Result<Vec<GoogleTaskListInfo>, String> {
    list_google_task_lists_impl(&google_state).await
}

#[tauri::command]
pub fn configure_task_sync(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
    enabled: bool,
    selected_lists: Vec<GoogleTaskListInfo>,
) -> Result<TaskSyncStatus, String> {
    configure_task_sync_impl(&db_state, &google_state, enabled, selected_lists)
}

#[tauri::command]
pub fn get_task_sync_status(db_state: State<'_, DbState>) -> Result<TaskSyncStatus, String> {
    get_task_sync_status_impl(&db_state)
}

#[tauri::command]
pub async fn sync_google_tasks(
    db_state: State<'_, DbState>,
    google_state: State<'_, GoogleAuthState>,
) -> Result<TaskSyncSummary, String> {
    sync_google_tasks_impl(&db_state, &google_state).await
}

#[tauri::command]
pub fn list_sync_conflicts(db_state: State<'_, DbState>) -> Result<Vec<SyncConflictItem>, String> {
    list_sync_conflicts_impl(&db_state)
}

#[tauri::command]
pub fn resolve_sync_conflict(
    db_state: State<'_, DbState>,
    conflict_id: String,
    resolution: String,
) -> Result<(), String> {
    resolve_sync_conflict_impl(&db_state, &conflict_id, &resolution)
}

#[tauri::command]
pub async fn pick_local_folder() -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(crate::local_files::native_pick_folder_dialog)
        .await
        .map_err(|e| format!("Folder picker task failed: {e}"))?
}

#[tauri::command]
pub fn list_local_folders(
    db_state: State<'_, DbState>,
) -> Result<Vec<crate::local_files::LocalAllowedFolder>, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::local_files::list_allowed_folders(&conn)
}

#[tauri::command]
pub fn add_local_folder(
    db_state: State<'_, DbState>,
    path: String,
    label: Option<String>,
) -> Result<crate::local_files::LocalAllowedFolder, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::local_files::add_allowed_folder(&conn, &path, label.as_deref())
}

#[tauri::command]
pub fn update_local_folder(
    db_state: State<'_, DbState>,
    id: String,
    label: Option<String>,
    enabled: Option<bool>,
) -> Result<crate::local_files::LocalAllowedFolder, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::local_files::update_allowed_folder(&conn, &id, label.as_deref(), enabled)
}

#[tauri::command]
pub fn remove_local_folder(
    db_state: State<'_, DbState>,
    id: String,
) -> Result<(), String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::local_files::remove_allowed_folder(&conn, &id)
}

#[tauri::command]
pub fn list_local_file_audit_logs(
    db_state: State<'_, DbState>,
    limit: Option<usize>,
) -> Result<Vec<crate::local_files::FileAuditEntry>, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::local_files::list_file_audit_logs(&conn, limit.unwrap_or(25))
}

#[tauri::command]
pub async fn get_dashboard_briefing(
    db_state: State<'_, DbState>,
    ai_state: State<'_, AiState>,
    force_refresh: Option<bool>,
) -> Result<crate::ai::briefing::DashboardBriefing, String> {
    // Serialize briefing generation so concurrent dashboard loads don't duplicate Gemini API calls
    let _guard = ai_state.briefing_lock.lock().await;

    let (analysis, cached, fast_model) = {
        let conn = db_state.0.lock().map_err(|e| e.to_string())?;
        let analysis =
            crate::ai::briefing::build_briefing_analysis(&conn, chrono::Local::now())?;
        let cached = crate::ai::briefing::load_cached_briefing(&conn);
        let (fast, _) = crate::ai::gemini::load_model_settings(&conn);
        (analysis, cached, fast)
    };

    let api_key = crate::ai::gemini::load_api_key();
    let result = crate::ai::briefing::generate_or_get_briefing(
        api_key.as_deref(),
        &fast_model,
        analysis,
        cached,
        force_refresh.unwrap_or(false),
    )
    .await;

    if result.source == "ai" {
        if let Ok(conn) = db_state.0.lock() {
            let _ = crate::ai::briefing::save_cached_briefing(&conn, &result);
        }
    }

    Ok(result)
}

#[tauri::command]
pub fn get_ai_usage_summary(
    db_state: State<'_, DbState>,
) -> Result<crate::ai::usage::AiUsageSummary, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::ai::usage::get_ai_usage_summary(&conn, chrono::Local::now())
}

#[tauri::command]
pub fn list_memories(
    db_state: State<'_, DbState>,
    category: Option<String>,
    query: Option<String>,
) -> Result<Vec<crate::ai::memory::MemoryRecord>, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::ai::memory::list_memories(&conn, category.as_deref(), query.as_deref())
}

#[tauri::command]
pub fn create_memory(
    db_state: State<'_, DbState>,
    input: crate::ai::memory::CreateMemoryInput,
) -> Result<crate::ai::memory::MemoryRecord, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::ai::memory::create_memory(&conn, input)
}

#[tauri::command]
pub fn update_memory(
    db_state: State<'_, DbState>,
    input: crate::ai::memory::UpdateMemoryInput,
) -> Result<crate::ai::memory::MemoryRecord, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::ai::memory::update_memory(&conn, input)
}

#[tauri::command]
pub fn delete_memory(db_state: State<'_, DbState>, id: String) -> Result<(), String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::ai::memory::delete_memory(&conn, &id)
}

#[tauri::command]
pub fn clear_all_memories(db_state: State<'_, DbState>) -> Result<usize, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::ai::memory::clear_all_memories(&conn)
}

#[tauri::command]
pub fn list_memory_entities(
    db_state: State<'_, DbState>,
) -> Result<Vec<crate::ai::memory::MemoryEntity>, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::ai::memory::list_entities(&conn)
}

#[tauri::command]
pub fn get_memory_settings(
    db_state: State<'_, DbState>,
) -> Result<crate::ai::memory::MemorySettings, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::ai::memory::get_memory_settings(&conn)
}

#[tauri::command]
pub fn update_memory_settings(
    db_state: State<'_, DbState>,
    auto_suggest: bool,
) -> Result<crate::ai::memory::MemorySettings, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::ai::memory::set_auto_suggest(&conn, auto_suggest)
}

#[tauri::command]
pub fn import_memories_from_notes(
    db_state: State<'_, DbState>,
) -> Result<crate::ai::memory::ImportMemoriesResult, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::ai::memory::import_memories_from_notes(&conn)
}

// ============================================================================
// FINANCE & PERSONAL CFO MODULE
// ============================================================================

#[tauri::command]
pub fn get_finance_overview(
    db_state: State<'_, DbState>,
) -> Result<crate::finance::FinanceOverview, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::get_finance_overview(&conn, chrono::Local::now())
}

#[tauri::command]
pub fn list_finance_accounts(
    db_state: State<'_, DbState>,
) -> Result<Vec<crate::finance::FinanceAccount>, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::list_accounts(&conn)
}

#[tauri::command]
pub fn create_finance_account(
    db_state: State<'_, DbState>,
    input: crate::finance::CreateAccountInput,
) -> Result<crate::finance::FinanceAccount, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::create_account(&conn, input)
}

#[tauri::command]
pub fn update_finance_account(
    db_state: State<'_, DbState>,
    input: crate::finance::UpdateAccountInput,
) -> Result<crate::finance::FinanceAccount, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::update_account(&conn, input)
}

#[tauri::command]
pub fn delete_finance_account(
    db_state: State<'_, DbState>,
    id: String,
) -> Result<(), String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::delete_account(&conn, &id)
}

#[tauri::command]
pub fn list_finance_transactions(
    db_state: State<'_, DbState>,
    limit: Option<usize>,
    currency: Option<String>,
    entity: Option<String>,
) -> Result<Vec<crate::finance::FinanceTransaction>, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::list_transactions(&conn, limit, currency.as_deref(), entity.as_deref())
}

#[tauri::command]
pub fn create_finance_transaction(
    db_state: State<'_, DbState>,
    input: crate::finance::CreateTransactionInput,
) -> Result<crate::finance::FinanceTransaction, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::create_transaction(&conn, input)
}

#[tauri::command]
pub fn update_finance_transaction(
    db_state: State<'_, DbState>,
    input: crate::finance::UpdateTransactionInput,
) -> Result<crate::finance::FinanceTransaction, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::update_transaction(&conn, input)
}

#[tauri::command]
pub fn delete_finance_transaction(
    db_state: State<'_, DbState>,
    id: String,
) -> Result<(), String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::delete_transaction(&conn, &id)
}

#[tauri::command]
pub fn list_finance_loans(
    db_state: State<'_, DbState>,
) -> Result<Vec<crate::finance::FinanceLoan>, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::list_loans(&conn)
}

#[tauri::command]
pub fn create_finance_loan(
    db_state: State<'_, DbState>,
    input: crate::finance::CreateLoanInput,
) -> Result<crate::finance::FinanceLoan, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::create_loan(&conn, input)
}

#[tauri::command]
pub fn record_finance_loan_repayment(
    db_state: State<'_, DbState>,
    input: crate::finance::RecordRepaymentInput,
) -> Result<crate::finance::FinanceLoan, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::record_loan_repayment(&conn, input)
}

#[tauri::command]
pub fn delete_finance_loan(
    db_state: State<'_, DbState>,
    id: String,
) -> Result<(), String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::delete_loan(&conn, &id)
}

#[tauri::command]
pub fn upsert_finance_budget(
    db_state: State<'_, DbState>,
    input: crate::finance::UpsertBudgetInput,
) -> Result<crate::finance::FinanceBudget, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::upsert_budget(&conn, input)
}

#[tauri::command]
pub fn delete_finance_budget(
    db_state: State<'_, DbState>,
    id: String,
) -> Result<(), String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance::delete_budget(&conn, &id)
}

// ============================================================================
// FINANCE: BILLS, RECURRING EXPENSES & LIVE AED/INR FX RATE
// ============================================================================

#[tauri::command]
pub fn get_bills_dashboard(
    db_state: State<'_, DbState>,
) -> Result<crate::finance_bills::BillsDashboard, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance_bills::get_bills_dashboard(&conn)
}

#[tauri::command]
pub fn create_recurring_rule(
    db_state: State<'_, DbState>,
    input: crate::finance_bills::CreateRecurringRuleInput,
) -> Result<crate::finance_bills::RecurringExpenseRule, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance_bills::create_recurring_rule(&conn, input)
}

#[tauri::command]
pub fn update_recurring_rule(
    db_state: State<'_, DbState>,
    input: crate::finance_bills::UpdateRecurringRuleInput,
) -> Result<crate::finance_bills::RecurringExpenseRule, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance_bills::update_recurring_rule(&conn, input)
}

#[tauri::command]
pub fn delete_recurring_rule(
    db_state: State<'_, DbState>,
    id: String,
) -> Result<(), String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance_bills::delete_recurring_rule(&conn, &id)
}

#[tauri::command]
pub fn delete_bill_occurrence(
    db_state: State<'_, DbState>,
    id: String,
) -> Result<(), String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance_bills::delete_bill_occurrence(&conn, &id)
}

#[tauri::command]
pub fn mark_bill_paid(
    db_state: State<'_, DbState>,
    input: crate::finance_bills::MarkBillPaidInput,
) -> Result<crate::finance_bills::BillOccurrence, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance_bills::mark_bill_paid(&conn, input)
}

#[tauri::command]
pub fn undo_bill_payment(
    db_state: State<'_, DbState>,
    bill_id: String,
) -> Result<crate::finance_bills::BillOccurrence, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance_bills::undo_bill_payment(&conn, &bill_id)
}

#[tauri::command]
pub async fn refresh_fx_rate(
    db_state: State<'_, DbState>,
) -> Result<crate::finance_bills::ExchangeRateInfo, String> {
    let api_url = {
        let conn = db_state.0.lock().map_err(|e| e.to_string())?;
        crate::finance_bills::get_fx_settings(&conn).api_url
    };
    match crate::finance_bills::fetch_live_fx_rate(&api_url).await {
        Ok((rate, provider)) => {
            let conn = db_state.0.lock().map_err(|e| e.to_string())?;
            crate::finance_bills::save_cached_fx_rate(&conn, rate, &provider)
        }
        Err(err) => {
            let conn = db_state.0.lock().map_err(|e| e.to_string())?;
            let mut cached = crate::finance_bills::get_cached_fx_rate(&conn);
            cached.error = Some(err);
            Ok(cached)
        }
    }
}

#[tauri::command]
pub fn update_fx_settings(
    db_state: State<'_, DbState>,
    display_currency: String,
    api_url: Option<String>,
) -> Result<crate::finance_bills::FxSettings, String> {
    let conn = db_state.0.lock().map_err(|e| e.to_string())?;
    crate::finance_bills::update_fx_settings(&conn, &display_currency, api_url.as_deref())
}
