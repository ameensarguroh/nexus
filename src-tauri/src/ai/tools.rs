use chrono::{Duration, NaiveDateTime};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::ai::intent::{AiIntent, ResolvedMode};
use crate::db::repository;
use crate::models::{
    AiProposal, CreateEventInput, CreateMilestoneInput, CreateNoteInput, CreateProjectInput,
    CreateTaskInput, UpdateEventInput, UpdateMilestoneInput, UpdateNoteInput, UpdateProjectInput,
    UpdateTaskInput,
};

pub const READ_ONLY_TOOLS: &[&str] = &[
    "list_tasks",
    "list_events",
    "list_notes",
    "list_projects",
    "list_milestones",
    "list_files",
    "search_files",
    "read_file",
    "get_file_metadata",
    "summarize_file",
];

pub const AUTONOMOUS_WRITE_TOOLS: &[&str] = &[
    "create_task",
    "update_task",
    "complete_task",
    "delete_task",
    "create_note",
    "update_note",
    "delete_note",
    "create_event",
    "update_event",
    "delete_event",
    "create_project",
    "update_project",
    "create_milestone",
    "update_milestone",
];

pub const DRIVE_READ_ONLY_TOOLS: &[&str] = &[
    "drive_list_folder",
    "drive_search_files",
    "drive_read_file",
];

pub const DRIVE_WRITE_TOOLS: &[&str] = &[
    "drive_create_folder",
    "drive_upload_file",
    "drive_rename_file",
    "drive_move_item",
    "drive_delete_item",
];

pub const PROPOSAL_WRITE_TOOLS: &[&str] = &[
    "propose_create_task",
    "propose_update_task",
    "propose_complete_task",
    "propose_create_event",
    "propose_create_note",
    "propose_create_file",
    "propose_edit_file",
    "propose_rename_file",
    "propose_move_file",
    "propose_delete_file",
    "propose_add_expense",
    "propose_record_income",
    "propose_create_loan",
    "propose_record_loan_repayment",
    "propose_create_upcoming_expense",
    "propose_categorize_transaction",
];

// ============================================================================
// TYPED TOOL ARGUMENT STRUCTURES
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListMilestonesArgs {
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposeCreateTaskArgs {
    pub title: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub priority: Option<String>,
    pub project_id: Option<String>,
    pub due_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposeUpdateTaskArgs {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
    pub priority: Option<String>,
    pub status: Option<String>,
    pub project_id: Option<String>,
    pub due_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposeCompleteTaskArgs {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposeCreateEventArgs {
    pub title: String,
    pub description: Option<String>,
    pub start_at: String,
    pub end_at: Option<String>,
    pub location: Option<String>,
    pub event_type: Option<String>,
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposeCreateNoteArgs {
    pub title: String,
    pub content: Option<String>,
    pub folder: Option<String>,
    pub pinned: Option<bool>,
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutedAiAction {
    pub action_type: String, // "create" | "update" | "complete" | "delete"
    pub entity_type: String, // "task" | "event" | "note" | "project" | "milestone"
    pub entity_id: String,
    pub title: String,
    pub summary: String,
    pub undoable: bool,
    pub sync_target: Option<String>, // "google_tasks" | "google_calendar" | None
    pub sync_status: Option<String>, // "synced" | "pending" | None
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolExecutionOutcome {
    ReadOnlyResult(String),
    ActionExecuted(ExecutedAiAction),
    ProposalCreated(AiProposal),
}

// ============================================================================
// OLLAMA TOOL SCHEMA DEFINITIONS
// ============================================================================

pub fn registered_read_only_ollama_tools() -> Vec<Value> {
    registered_ollama_tools()
        .into_iter()
        .filter(|t| {
            let name = t["function"]["name"].as_str().unwrap_or("");
            READ_ONLY_TOOLS.contains(&name) || DRIVE_READ_ONLY_TOOLS.contains(&name)
        })
        .collect()
}

/// Returns a focused tool list for `ActionRequest` turns so small local models (Qwen3 4B)
/// reliably invoke Calendar/Task/Note/Project tools without schema bloat, while still
/// including Drive or Local PC tools whenever Drive or file keywords appear.
pub fn scoped_action_ollama_tools(context_text: &str) -> Vec<Value> {
    let lower = context_text.to_lowercase();
    let wants_drive = lower.contains("drive") || lower.contains("google drive");
    let wants_files = lower.contains("file")
        || lower.contains("folder")
        || lower.contains("documents")
        || lower.contains(".txt")
        || lower.contains(".md")
        || lower.contains(".csv")
        || lower.contains(".docx");

    registered_ollama_tools()
        .into_iter()
        .filter(|t| {
            let name = t["function"]["name"].as_str().unwrap_or("");
            if name.starts_with("drive_") {
                return wants_drive;
            }
            if name.ends_with("_file") || name == "list_files" || name == "search_files" || name == "get_file_metadata" {
                return wants_files;
            }
            // Keep core read-only + autonomous productivity tools
            !PROPOSAL_WRITE_TOOLS.contains(&name)
        })
        .collect()
}

/// Mode- and intent-aware narrow tool selection:
/// - GeneralConversation: 0 tools.
/// - Quick ActionRequest: exact 1–3 matching tools (e.g. create_event/list_events or create_task/complete_task/list_tasks).
/// - Balanced: 5–8 domain-scoped tools.
/// - Deep: broader scoped toolset.
pub fn narrow_tools_for_mode(
    mode: ResolvedMode,
    intent: AiIntent,
    scope_text: &str,
) -> Vec<Value> {
    if intent == AiIntent::GeneralConversation {
        return Vec::new();
    }

    let lower = scope_text.to_lowercase();
    let wants_drive = lower.contains("drive") || lower.contains("google drive");
    let wants_files = lower.contains("file")
        || lower.contains("folder")
        || lower.contains("documents")
        || lower.contains(".txt")
        || lower.contains(".md")
        || lower.contains(".csv")
        || lower.contains(".docx");

    if intent == AiIntent::ProductivityQuery {
        if mode == ResolvedMode::Deep {
            return registered_read_only_ollama_tools()
                .into_iter()
                .filter(|t| {
                    let n = t["function"]["name"].as_str().unwrap_or("");
                    if n.starts_with("drive_") { wants_drive } else { true }
                })
                .collect();
        }
        // Quick / Balanced ProductivityQuery: core 5 read-only tools (+ drive/files only if mentioned)
        return registered_read_only_ollama_tools()
            .into_iter()
            .filter(|t| {
                let n = t["function"]["name"].as_str().unwrap_or("");
                if n.starts_with("drive_") {
                    return wants_drive;
                }
                if n.ends_with("_file") || n == "list_files" || n == "search_files" || n == "get_file_metadata" {
                    return wants_files;
                }
                true
            })
            .collect();
    }

    // ActionRequest
    if mode == ResolvedMode::Deep {
        return scoped_action_ollama_tools(scope_text);
    }

    if mode == ResolvedMode::Quick {
        let mut allowed: Vec<&str> = Vec::new();
        if wants_files {
            allowed.extend([
                "list_files",
                "search_files",
                "read_file",
                "propose_create_file",
                "propose_edit_file",
            ]);
        } else if wants_drive {
            allowed.extend(["drive_list_folder", "drive_search_files", "drive_create_folder", "drive_upload_file"]);
        } else if lower.contains("calendar") || lower.contains("event") || lower.contains("meeting") || lower.contains("schedule") {
            allowed.extend(["create_event", "list_events"]);
            if lower.contains("update") || lower.contains("reschedule") || lower.contains("change") {
                allowed.push("update_event");
            }
            if lower.contains("delete") || lower.contains("remove") || lower.contains("cancel") {
                allowed.push("delete_event");
            }
        } else if lower.contains("note") || lower.contains("jot down") {
            allowed.extend(["create_note", "list_notes"]);
            if lower.contains("update") || lower.contains("edit") {
                allowed.push("update_note");
            }
            if lower.contains("delete") {
                allowed.push("delete_note");
            }
        } else {
            // Default Quick productivity action: tasks
            allowed.extend(["create_task", "complete_task", "list_tasks"]);
            if lower.contains("update") || lower.contains("edit") || lower.contains("change") {
                allowed.push("update_task");
            }
            if lower.contains("delete") || lower.contains("remove") {
                allowed.push("delete_task");
            }
        }
        return registered_ollama_tools()
            .into_iter()
            .filter(|t| {
                let n = t["function"]["name"].as_str().unwrap_or("");
                allowed.contains(&n)
            })
            .collect();
    }

    // Balanced ActionRequest: ~6-8 core domain tools (excluding Drive/PC files unless requested)
    let balanced_core = [
        "list_tasks",
        "list_events",
        "list_projects",
        "create_task",
        "update_task",
        "complete_task",
        "create_event",
        "create_note",
    ];
    registered_ollama_tools()
        .into_iter()
        .filter(|t| {
            let n = t["function"]["name"].as_str().unwrap_or("");
            if wants_drive && n.starts_with("drive_") {
                return true;
            }
            if wants_files && (n.ends_with("_file") || n == "list_files" || n == "search_files") {
                return true;
            }
            balanced_core.contains(&n)
        })
        .collect()
}

pub fn registered_ollama_tools() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "list_tasks",
                "description": "Read-only: list the user's tasks from NEXUS SQLite.",
                "parameters": { "type": "object", "properties": {}, "required": [] }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_events",
                "description": "Read-only: list the user's calendar events from NEXUS SQLite.",
                "parameters": { "type": "object", "properties": {}, "required": [] }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_notes",
                "description": "Read-only: list the user's notes from NEXUS SQLite.",
                "parameters": { "type": "object", "properties": {}, "required": [] }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_projects",
                "description": "Read-only: list the user's projects and progress from NEXUS SQLite.",
                "parameters": { "type": "object", "properties": {}, "required": [] }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_milestones",
                "description": "Read-only: list project milestones, optionally filtered by projectId.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "projectId": { "type": "string", "description": "Optional project ID filter" }
                    },
                    "required": []
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "create_task",
                "description": "Directly create a new task in NEXUS SQLite.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "description": { "type": "string" },
                        "category": { "type": "string" },
                        "priority": { "type": "string", "enum": ["low", "normal", "high"] },
                        "projectId": { "type": "string" },
                        "dueAt": { "type": "string", "description": "ISO-8601 date or date-time" }
                    },
                    "required": ["title"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "update_task",
                "description": "Directly update an existing task in NEXUS SQLite.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "title": { "type": "string" },
                        "description": { "type": "string" },
                        "category": { "type": "string" },
                        "priority": { "type": "string", "enum": ["low", "normal", "high"] },
                        "status": { "type": "string", "enum": ["pending", "in_progress", "completed"] },
                        "projectId": { "type": "string" },
                        "dueAt": { "type": "string" }
                    },
                    "required": ["id"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "complete_task",
                "description": "Directly mark an existing task as completed.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" }
                    },
                    "required": ["id"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "delete_task",
                "description": "Directly soft-delete a specific task (recoverable via Undo).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" }
                    },
                    "required": ["id"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "create_event",
                "description": "Directly create a calendar event in NEXUS SQLite.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "description": { "type": "string" },
                        "startAt": { "type": "string", "description": "ISO-8601 start date or date-time" },
                        "endAt": { "type": "string", "description": "Optional ISO-8601 end date or date-time" },
                        "location": { "type": "string" },
                        "eventType": { "type": "string", "enum": ["meeting", "lecture", "focus", "reminder"] },
                        "projectId": { "type": "string" }
                    },
                    "required": ["title", "startAt"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "update_event",
                "description": "Directly update an existing calendar event.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "title": { "type": "string" },
                        "description": { "type": "string" },
                        "startAt": { "type": "string" },
                        "endAt": { "type": "string" },
                        "location": { "type": "string" },
                        "eventType": { "type": "string", "enum": ["meeting", "lecture", "focus", "reminder"] },
                        "projectId": { "type": "string" }
                    },
                    "required": ["id"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "delete_event",
                "description": "Directly soft-delete a specific calendar event (recoverable via Undo).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" }
                    },
                    "required": ["id"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "create_note",
                "description": "Directly create a note in NEXUS SQLite.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "content": { "type": "string" },
                        "folder": { "type": "string" },
                        "pinned": { "type": "boolean" },
                        "projectId": { "type": "string" }
                    },
                    "required": ["title"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "update_note",
                "description": "Directly update an existing note.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "title": { "type": "string" },
                        "content": { "type": "string" },
                        "folder": { "type": "string" },
                        "pinned": { "type": "boolean" },
                        "projectId": { "type": "string" }
                    },
                    "required": ["id"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "delete_note",
                "description": "Directly soft-delete a specific note (recoverable via Undo).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" }
                    },
                    "required": ["id"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "create_project",
                "description": "Directly create a new project.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "description": { "type": "string" },
                        "status": { "type": "string", "enum": ["Planning", "Active", "On Hold", "Completed"] },
                        "priority": { "type": "string", "enum": ["low", "normal", "high"] },
                        "startDate": { "type": "string" },
                        "targetDeadline": { "type": "string" }
                    },
                    "required": ["name"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "update_project",
                "description": "Directly update an existing project.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "name": { "type": "string" },
                        "description": { "type": "string" },
                        "status": { "type": "string", "enum": ["Planning", "Active", "On Hold", "Completed"] },
                        "priority": { "type": "string", "enum": ["low", "normal", "high"] },
                        "targetDeadline": { "type": "string" },
                        "archived": { "type": "boolean" }
                    },
                    "required": ["id"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "create_milestone",
                "description": "Directly create a milestone on a project.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "projectId": { "type": "string" },
                        "title": { "type": "string" },
                        "dueAt": { "type": "string" }
                    },
                    "required": ["projectId", "title"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "update_milestone",
                "description": "Directly update or complete a project milestone.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "title": { "type": "string" },
                        "dueAt": { "type": "string" },
                        "completed": { "type": "boolean" }
                    },
                    "required": ["id"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "drive_list_folder",
                "description": "Read-only: list files and subfolders inside the authorized Google Drive root folder (or a subfolderId inside it).",
                "parameters": {
                    "type": "object",
                    "properties": { "folderId": { "type": "string" } },
                    "required": []
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "drive_search_files",
                "description": "Read-only: search files by name strictly within the authorized Google Drive root folder.",
                "parameters": {
                    "type": "object",
                    "properties": { "query": { "type": "string" } },
                    "required": ["query"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "drive_read_file",
                "description": "Read-only: read text content of a supported document inside the authorized Google Drive root folder.",
                "parameters": {
                    "type": "object",
                    "properties": { "fileId": { "type": "string" } },
                    "required": ["fileId"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "drive_create_folder",
                "description": "Create a subfolder inside the authorized Google Drive root folder.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "parentFolderId": { "type": "string" },
                        "name": { "type": "string" }
                    },
                    "required": ["name"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "drive_upload_file",
                "description": "Create/upload a text file inside the authorized Google Drive root folder.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "parentFolderId": { "type": "string" },
                        "name": { "type": "string" },
                        "content": { "type": "string" }
                    },
                    "required": ["name", "content"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "drive_rename_file",
                "description": "Rename a file or folder inside the authorized Google Drive root folder.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "itemId": { "type": "string" },
                        "newName": { "type": "string" }
                    },
                    "required": ["itemId", "newName"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "drive_move_item",
                "description": "Move a file or folder between folders inside the authorized Google Drive root folder.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "itemId": { "type": "string" },
                        "destinationFolderId": { "type": "string" }
                    },
                    "required": ["itemId", "destinationFolderId"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "drive_delete_item",
                "description": "Move a single file or folder inside the authorized Google Drive root folder to Trash.",
                "parameters": {
                    "type": "object",
                    "properties": { "itemId": { "type": "string" } },
                    "required": ["itemId"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_files",
                "description": "Read-only: list files and folders inside approved Local PC Access folders.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "folder_path": { "type": "string", "description": "Optional specific approved folder path" },
                        "recursive": { "type": "boolean" },
                        "limit": { "type": "integer" }
                    },
                    "required": []
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "search_files",
                "description": "Read-only: search filenames and text content inside approved Local PC Access folders.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Search keyword or phrase" },
                        "folder_path": { "type": "string" },
                        "search_content": { "type": "boolean" },
                        "limit": { "type": "integer" }
                    },
                    "required": ["query"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Read-only: read text content of a file inside an approved Local PC Access folder (TXT, MD, CSV, JSON, LOG, DOCX, XLSX).",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "get_file_metadata",
                "description": "Read-only: get size, timestamps, and extension for a local file inside an approved folder.",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "summarize_file",
                "description": "Read-only: inspect and extract a local file's content and stats for summarization.",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "propose_create_file",
                "description": "Propose creating a new local file inside an approved Local PC Access folder (requires user approval).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "content": { "type": "string" },
                        "overwrite": { "type": "boolean" }
                    },
                    "required": ["path", "content"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "propose_edit_file",
                "description": "Propose editing/appending an existing local file inside an approved folder (requires user approval).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "content": { "type": "string" },
                        "mode": { "type": "string", "enum": ["replace", "append"] }
                    },
                    "required": ["path", "content"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "propose_rename_file",
                "description": "Propose renaming a local file inside an approved folder (requires user approval).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "new_name": { "type": "string" }
                    },
                    "required": ["path", "new_name"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "propose_move_file",
                "description": "Propose moving a local file between approved folders (requires user approval).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "source_path": { "type": "string" },
                        "destination_path": { "type": "string" }
                    },
                    "required": ["source_path", "destination_path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "propose_delete_file",
                "description": "Propose deleting a local file inside an approved folder (requires user approval).",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "propose_add_expense",
                "description": "Propose adding a completed expense to NEXUS Finance (requires explicit user approval).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "amount": { "type": "number" },
                        "currency": { "type": "string", "enum": ["AED", "INR", "USD"] },
                        "description": { "type": "string" },
                        "category": { "type": "string" },
                        "entity": { "type": "string" },
                        "txDate": { "type": "string" },
                        "isRecurring": { "type": "boolean" }
                    },
                    "required": ["amount", "description"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "propose_record_income",
                "description": "Propose recording actual received income in NEXUS Finance (requires explicit user approval).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "amount": { "type": "number" },
                        "currency": { "type": "string", "enum": ["AED", "INR", "USD"] },
                        "description": { "type": "string" },
                        "category": { "type": "string" },
                        "entity": { "type": "string" },
                        "txDate": { "type": "string" }
                    },
                    "required": ["amount", "description"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "propose_create_upcoming_expense",
                "description": "Propose scheduling an upcoming/pending expense like rent or mess payment (requires explicit user approval).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "amount": { "type": "number" },
                        "currency": { "type": "string", "enum": ["AED", "INR", "USD"] },
                        "description": { "type": "string" },
                        "category": { "type": "string" },
                        "entity": { "type": "string" },
                        "txDate": { "type": "string" },
                        "isRecurring": { "type": "boolean" }
                    },
                    "required": ["amount", "description"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "propose_create_loan",
                "description": "Propose creating a loan or debt record in NEXUS Finance (requires explicit user approval).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "direction": { "type": "string", "enum": ["owed_by_me", "owed_to_me"] },
                        "counterparty": { "type": "string" },
                        "principalAmount": { "type": "number" },
                        "currency": { "type": "string", "enum": ["AED", "INR", "USD"] },
                        "dueDate": { "type": "string" },
                        "entity": { "type": "string" },
                        "notes": { "type": "string" }
                    },
                    "required": ["direction", "counterparty", "principalAmount"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "propose_record_loan_repayment",
                "description": "Propose recording a repayment against an active loan (requires explicit user approval).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "loanId": { "type": "string" },
                        "amount": { "type": "number" },
                        "txDate": { "type": "string" },
                        "notes": { "type": "string" }
                    },
                    "required": ["loanId", "amount"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "propose_categorize_transaction",
                "description": "Propose updating the category of an existing transaction (requires explicit user approval).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "category": { "type": "string" }
                    },
                    "required": ["id", "category"]
                }
            }
        }),
    ]
}

// ============================================================================
// VALIDATION & DISPATCH
// ============================================================================

pub fn dispatch_tool_call(
    conn: &Connection,
    conversation_id: &str,
    tool_name: &str,
    raw_args: Value,
) -> Result<ToolExecutionOutcome, String> {
    if READ_ONLY_TOOLS.contains(&tool_name) {
        let json_str = execute_read_only_tool(conn, tool_name, raw_args)?;
        return Ok(ToolExecutionOutcome::ReadOnlyResult(json_str));
    }

    if AUTONOMOUS_WRITE_TOOLS.contains(&tool_name) {
        let executed = execute_autonomous_tool(conn, tool_name, raw_args)?;
        return Ok(ToolExecutionOutcome::ActionExecuted(executed));
    }

    if PROPOSAL_WRITE_TOOLS.contains(&tool_name) {
        let proposal = create_validated_proposal(conn, conversation_id, tool_name, raw_args)?;
        return Ok(ToolExecutionOutcome::ProposalCreated(proposal));
    }

    Err(format!("Tool '{tool_name}' is not registered in NEXUS"))
}

/// Normalizes arbitrary model-supplied event types (e.g. "birthday", "party")
/// into the SQLite CHECK-constrained values: meeting | lecture | focus | reminder.
fn normalize_event_type(raw: Option<String>) -> Option<String> {
    let val = raw?;
    let lower = val.trim().to_lowercase();
    if lower.is_empty() {
        return None;
    }
    match lower.as_str() {
        "meeting" | "lecture" | "focus" | "reminder" => Some(lower),
        "birthday" | "anniversary" | "personal" | "visit" | "party" | "celebration" => {
            Some("reminder".to_string())
        }
        _ => Some("meeting".to_string()),
    }
}

/// Computes a default 1-hour `end_at` when `end_at` is omitted and `start_at` has `YYYY-MM-DDTHH:MM:SS`.
fn default_event_end(start_at: &str, end_at: Option<String>) -> Option<String> {
    if let Some(raw_end) = end_at {
        if let Ok(norm) = normalize_event_datetime(&raw_end) {
            return Some(norm);
        }
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(start_at.trim(), "%Y-%m-%dT%H:%M:%S") {
        return Some((ndt + Duration::hours(1)).format("%Y-%m-%dT%H:%M:%S").to_string());
    }
    None
}

/// Validates and normalizes AI-supplied event date/time strings into ISO-8601
/// (`YYYY-MM-DD`, `YYYY-MM-DDTHH:MM:SS`, or RFC3339). Rejects invalid/unparseable dates.
pub fn normalize_event_datetime(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Event date/time cannot be empty.".to_string());
    }
    if chrono::DateTime::parse_from_rfc3339(trimmed).is_ok() {
        return Ok(trimmed.to_string());
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S") {
        return Ok(ndt.format("%Y-%m-%dT%H:%M:%S").to_string());
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S") {
        return Ok(ndt.format("%Y-%m-%dT%H:%M:%S").to_string());
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M") {
        return Ok(ndt.format("%Y-%m-%dT%H:%M:%S").to_string());
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M") {
        return Ok(ndt.format("%Y-%m-%dT%H:%M:%S").to_string());
    }
    if let Ok(nd) = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return Ok(nd.format("%Y-%m-%d").to_string());
    }
    Err(format!(
        "Invalid event date/time '{}'. Expected ISO-8601 format like YYYY-MM-DD or YYYY-MM-DDTHH:MM:SS.",
        trimmed
    ))
}

/// Detects when a model printed raw tool-call syntax as plain text instead of
/// emitting a structured `tool_calls` payload.
pub fn looks_like_raw_tool_syntax(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "create_event(",
        "create_task(",
        "update_task(",
        "complete_task(",
        "delete_task(",
        "create_note(",
        "update_event(",
        "delete_event(",
        "propose_create_",
        "<tool_call>",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

/// Detects when the assistant claims a task/event/note/project was created, added,
/// scheduled, or saved even though no database mutation tool was executed.
pub fn looks_like_false_action_confirmation(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    if lower.is_empty() {
        return false;
    }
    // If it's asking a question to clarify missing info, it's not a confirmation
    if lower.ends_with('?') && !lower.contains("i've added") && !lower.contains("i have added") {
        return false;
    }
    let claim_markers = [
        "i've added",
        "i have added",
        "i've created",
        "i have created",
        "i've scheduled",
        "i have scheduled",
        "got it! added",
        "got it, added",
        "got it! created",
        "got it! scheduled",
        "added '",
        "added \"",
        "created '",
        "created \"",
        "scheduled '",
        "scheduled \"",
        "saved '",
        "saved \"",
        "done! added",
        "done! created",
        "done! scheduled",
        "is now on your calendar",
        "on your calendar for",
        "has been added",
        "have been added",
        "has been created",
        "have been created",
        "has been scheduled",
        "have been scheduled",
        "successfully added",
        "successfully created",
        "successfully scheduled",
        "added both",
        "created both",
        "both events are set",
        "events are set",
        "added to your calendar",
        "added to nexus calendar",
        "added to your tasks",
        "added to your",
        "add ho gaya",
        "add ho gaye",
        "add kar raha",
        "add kar rahi",
        "add kar diya",
        "add kar diye",
        "create ho gaya",
        "create ho gaye",
        "schedule ho gaya",
        "schedule ho gaye",
        "save ho gaya",
        "save ho gaye",
        "mention kar diya",
        "mention ho gaya",
        "save kar diya",
        "save kar diye",
        "schedule kar diya",
        "schedule kar diye",
        "set kar diya",
        "set kar diye",
        "create kar diya",
        "create kar diye",
        "bana diya hai",
        "bana diye hain",
    ];
    claim_markers.iter().any(|m| lower.contains(m))
}

fn same_date_prefix(a: Option<&str>, b: Option<&str>) -> bool {
    match (a.map(str::trim), b.map(str::trim)) {
        (Some(x), Some(y)) => x.get(0..10) == y.get(0..10),
        (None, None) => true,
        _ => false,
    }
}

pub fn execute_autonomous_tool(
    conn: &Connection,
    tool_name: &str,
    raw_args: Value,
) -> Result<ExecutedAiAction, String> {
    match tool_name {
        "create_task" => {
            let mut args: ProposeCreateTaskArgs = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid create_task arguments: {e}"))?;
            args.project_id = resolve_project_id(conn, args.project_id.as_deref())?;
            let title_trimmed = args.title.trim().to_string();
            let existing = repository::list_tasks(conn)?.into_iter().find(|t| {
                t.status != "completed"
                    && t.title.trim().eq_ignore_ascii_case(&title_trimmed)
                    && same_date_prefix(t.due_at.as_deref(), args.due_at.as_deref())
            });
            if let Some(dup) = existing {
                return Ok(ExecutedAiAction {
                    action_type: "duplicate_prevented".into(),
                    entity_type: "task".into(),
                    entity_id: dup.id,
                    title: dup.title.clone(),
                    summary: format!("Task \"{}\" already exists (no duplicate created)", dup.title),
                    undoable: false,
                    sync_target: Some("google_tasks".into()),
                    sync_status: None,
                });
            }
            let task = repository::create_task(
                conn,
                CreateTaskInput {
                    project_id: args.project_id,
                    title: title_trimmed,
                    description: args.description,
                    category: args.category,
                    priority: args.priority.map(|p| p.to_lowercase()),
                    due_at: args.due_at,
                },
            )?;
            let verified = repository::get_task(conn, &task.id)
                .map_err(|_| format!("Verification failed: task '{}' was not found after insert.", task.id))?;
            Ok(ExecutedAiAction {
                action_type: "create".into(),
                entity_type: "task".into(),
                entity_id: verified.id,
                title: verified.title.clone(),
                summary: format!("Created task \"{}\"", verified.title),
                undoable: false,
                sync_target: Some("google_tasks".into()),
                sync_status: None,
            })
        }
        "update_task" => {
            let mut args: ProposeUpdateTaskArgs = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid update_task arguments: {e}"))?;
            args.project_id = resolve_project_id(conn, args.project_id.as_deref())?;
            let task = repository::update_task(
                conn,
                UpdateTaskInput {
                    id: args.id,
                    project_id: args.project_id.map(Some),
                    title: args.title,
                    description: args.description,
                    category: args.category,
                    priority: args.priority,
                    status: args.status,
                    due_at: args.due_at.map(Some),
                },
            )?;
            Ok(ExecutedAiAction {
                action_type: "update".into(),
                entity_type: "task".into(),
                entity_id: task.id,
                title: task.title.clone(),
                summary: format!("Updated task \"{}\"", task.title),
                undoable: false,
                sync_target: Some("google_tasks".into()),
                sync_status: None,
            })
        }
        "complete_task" => {
            let args: ProposeCompleteTaskArgs = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid complete_task arguments: {e}"))?;
            let task = repository::update_task(
                conn,
                UpdateTaskInput {
                    id: args.id,
                    project_id: None,
                    title: None,
                    description: None,
                    category: None,
                    priority: None,
                    status: Some("completed".into()),
                    due_at: None,
                },
            )?;
            Ok(ExecutedAiAction {
                action_type: "complete".into(),
                entity_type: "task".into(),
                entity_id: task.id,
                title: task.title.clone(),
                summary: format!("Completed task \"{}\"", task.title),
                undoable: false,
                sync_target: Some("google_tasks".into()),
                sync_status: None,
            })
        }
        "delete_task" => {
            let id = raw_args
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Task id is required for delete_task".to_string())?;
            let deleted = repository::soft_delete_task(conn, id)?;
            Ok(ExecutedAiAction {
                action_type: "delete".into(),
                entity_type: "task".into(),
                entity_id: deleted.id,
                title: deleted.title.clone(),
                summary: format!("Deleted task \"{}\"", deleted.title),
                undoable: true,
                sync_target: Some("google_tasks".into()),
                sync_status: None,
            })
        }
        "create_event" => {
            let mut args: ProposeCreateEventArgs = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid create_event arguments: {e}"))?;
            args.project_id = resolve_project_id(conn, args.project_id.as_deref())?;
            let title_trimmed = args.title.trim().to_string();
            let normalized_start = normalize_event_datetime(&args.start_at)?;
            let new_loc = args.location.as_deref().unwrap_or("").trim().to_lowercase();
            let new_words: Vec<String> = title_trimmed
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| w.len() >= 4 && !matches!(*w, "meeting" | "event" | "with" | "from" | "this"))
                .map(str::to_string)
                .collect();
            let existing = repository::list_events(conn)?.into_iter().find(|ev| {
                let same_title_date = ev.title.trim().eq_ignore_ascii_case(&title_trimmed)
                    && same_date_prefix(Some(&ev.start_at), Some(&normalized_start));
                if same_title_date {
                    return true;
                }
                let same_minute = ev.start_at.get(0..16).is_some()
                    && ev.start_at.get(0..16) == normalized_start.get(0..16);
                if !same_minute {
                    return false;
                }
                let same_loc = !new_loc.is_empty()
                    && !ev.location.trim().is_empty()
                    && ev.location.trim().to_lowercase() == new_loc;
                let ev_title_lower = ev.title.to_lowercase();
                let overlapping_word = new_words.iter().any(|w| ev_title_lower.contains(w));
                same_loc || overlapping_word
            });
            if let Some(dup) = existing {
                return Ok(ExecutedAiAction {
                    action_type: "duplicate_prevented".into(),
                    entity_type: "event".into(),
                    entity_id: dup.id,
                    title: dup.title.clone(),
                    summary: format!(
                        "Calendar event \"{}\" already exists at {} (no duplicate created)",
                        dup.title, dup.start_at
                    ),
                    undoable: false,
                    sync_target: Some("google_calendar".into()),
                    sync_status: None,
                });
            }
            let end_at = default_event_end(&normalized_start, args.end_at);
            let event_type = normalize_event_type(args.event_type);
            let event = repository::create_event(
                conn,
                CreateEventInput {
                    title: title_trimmed,
                    description: args.description,
                    start_at: normalized_start,
                    end_at,
                    location: args.location,
                    event_type,
                    event_kind: None,
                    availability: None,
                    all_day: None,
                    project_id: args.project_id,
                },
            )?;
            let verified = repository::get_event(conn, &event.id)
                .map_err(|_| format!("Verification failed: event '{}' was not found after insert.", event.id))?;
            Ok(ExecutedAiAction {
                action_type: "create".into(),
                entity_type: "event".into(),
                entity_id: verified.id,
                title: verified.title.clone(),
                summary: format!("Scheduled event \"{}\"", verified.title),
                undoable: false,
                sync_target: Some("google_calendar".into()),
                sync_status: None,
            })
        }
        "update_event" => {
            let mut input: UpdateEventInput = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid update_event arguments: {e}"))?;
            input.event_type = normalize_event_type(input.event_type);
            if let Some(ref s) = input.start_at {
                input.start_at = Some(normalize_event_datetime(s)?);
            }
            if let Some(Some(ref e)) = input.end_at {
                input.end_at = Some(Some(normalize_event_datetime(e)?));
            }
            let event = repository::update_event(conn, input)?;
            let verified = repository::get_event(conn, &event.id)
                .map_err(|_| format!("Verification failed: event '{}' was not found after update.", event.id))?;
            Ok(ExecutedAiAction {
                action_type: "update".into(),
                entity_type: "event".into(),
                entity_id: verified.id,
                title: verified.title.clone(),
                summary: format!("Updated event \"{}\"", verified.title),
                undoable: false,
                sync_target: Some("google_calendar".into()),
                sync_status: None,
            })
        }
        "delete_event" => {
            let id = raw_args
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Event id is required for delete_event".to_string())?;
            let deleted = repository::soft_delete_event(conn, id)?;
            Ok(ExecutedAiAction {
                action_type: "delete".into(),
                entity_type: "event".into(),
                entity_id: deleted.id,
                title: deleted.title.clone(),
                summary: format!("Deleted event \"{}\"", deleted.title),
                undoable: true,
                sync_target: Some("google_calendar".into()),
                sync_status: None,
            })
        }
        "create_note" => {
            let mut args: ProposeCreateNoteArgs = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid create_note arguments: {e}"))?;
            args.project_id = resolve_project_id(conn, args.project_id.as_deref())?;
            let note = repository::create_note(
                conn,
                CreateNoteInput {
                    title: args.title,
                    content: args.content,
                    folder: args.folder,
                    pinned: args.pinned,
                    project_id: args.project_id,
                },
            )?;
            Ok(ExecutedAiAction {
                action_type: "create".into(),
                entity_type: "note".into(),
                entity_id: note.id,
                title: note.title.clone(),
                summary: format!("Created note \"{}\"", note.title),
                undoable: false,
                sync_target: None,
                sync_status: None,
            })
        }
        "update_note" => {
            let input: UpdateNoteInput = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid update_note arguments: {e}"))?;
            let note = repository::update_note(conn, input)?;
            Ok(ExecutedAiAction {
                action_type: "update".into(),
                entity_type: "note".into(),
                entity_id: note.id,
                title: note.title.clone(),
                summary: format!("Updated note \"{}\"", note.title),
                undoable: false,
                sync_target: None,
                sync_status: None,
            })
        }
        "delete_note" => {
            let id = raw_args
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Note id is required for delete_note".to_string())?;
            let deleted = repository::soft_delete_note(conn, id)?;
            Ok(ExecutedAiAction {
                action_type: "delete".into(),
                entity_type: "note".into(),
                entity_id: deleted.id,
                title: deleted.title.clone(),
                summary: format!("Deleted note \"{}\"", deleted.title),
                undoable: true,
                sync_target: None,
                sync_status: None,
            })
        }
        "create_project" => {
            let input: CreateProjectInput = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid create_project arguments: {e}"))?;
            let proj = repository::create_project(conn, input)?;
            Ok(ExecutedAiAction {
                action_type: "create".into(),
                entity_type: "project".into(),
                entity_id: proj.id,
                title: proj.name.clone(),
                summary: format!("Created project \"{}\"", proj.name),
                undoable: false,
                sync_target: None,
                sync_status: None,
            })
        }
        "update_project" => {
            let input: UpdateProjectInput = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid update_project arguments: {e}"))?;
            let proj = repository::update_project(conn, input)?;
            Ok(ExecutedAiAction {
                action_type: "update".into(),
                entity_type: "project".into(),
                entity_id: proj.id,
                title: proj.name.clone(),
                summary: format!("Updated project \"{}\"", proj.name),
                undoable: false,
                sync_target: None,
                sync_status: None,
            })
        }
        "create_milestone" => {
            let input: CreateMilestoneInput = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid create_milestone arguments: {e}"))?;
            let m = repository::create_milestone(conn, input)?;
            Ok(ExecutedAiAction {
                action_type: "create".into(),
                entity_type: "milestone".into(),
                entity_id: m.id,
                title: m.title.clone(),
                summary: format!("Created milestone \"{}\"", m.title),
                undoable: false,
                sync_target: None,
                sync_status: None,
            })
        }
        "update_milestone" => {
            let input: UpdateMilestoneInput = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid update_milestone arguments: {e}"))?;
            let m = repository::update_milestone(conn, input)?;
            Ok(ExecutedAiAction {
                action_type: "update".into(),
                entity_type: "milestone".into(),
                entity_id: m.id,
                title: m.title.clone(),
                summary: format!("Updated milestone \"{}\"", m.title),
                undoable: false,
                sync_target: None,
                sync_status: None,
            })
        }
        _ => Err(format!("Tool '{tool_name}' is not an autonomous write tool")),
    }
}

pub fn execute_read_only_tool(
    conn: &Connection,
    tool_name: &str,
    raw_args: Value,
) -> Result<String, String> {
    match tool_name {
        "list_tasks" => {
            let tasks = repository::list_tasks(conn)?;
            serde_json::to_string(&tasks).map_err(|e| e.to_string())
        }
        "list_events" => {
            let events = repository::list_events(conn)?;
            serde_json::to_string(&events).map_err(|e| e.to_string())
        }
        "list_notes" => {
            let notes = repository::list_notes(conn)?;
            serde_json::to_string(&notes).map_err(|e| e.to_string())
        }
        "list_projects" => {
            let projects = repository::list_projects(conn)?;
            serde_json::to_string(&projects).map_err(|e| e.to_string())
        }
        "list_milestones" => {
            let args: ListMilestonesArgs = serde_json::from_value(raw_args)
                .unwrap_or(ListMilestonesArgs { project_id: None });
            let milestones = repository::list_milestones(conn, args.project_id.as_deref())?;
            serde_json::to_string(&milestones).map_err(|e| e.to_string())
        }
        "list_files" => crate::local_files::tool_list_files(conn, &raw_args)
            .and_then(|v| serde_json::to_string(&v).map_err(|e| e.to_string())),
        "search_files" => crate::local_files::tool_search_files(conn, &raw_args)
            .and_then(|v| serde_json::to_string(&v).map_err(|e| e.to_string())),
        "read_file" => crate::local_files::tool_read_file(conn, &raw_args)
            .and_then(|v| serde_json::to_string(&v).map_err(|e| e.to_string())),
        "get_file_metadata" => crate::local_files::tool_get_file_metadata(conn, &raw_args)
            .and_then(|v| serde_json::to_string(&v).map_err(|e| e.to_string())),
        "summarize_file" => crate::local_files::tool_summarize_file(conn, &raw_args)
            .and_then(|v| serde_json::to_string(&v).map_err(|e| e.to_string())),
        _ => Err(format!("Unknown read-only tool '{tool_name}'")),
    }
}

fn resolve_project_id(conn: &Connection, raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(val) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if let Ok(proj) = repository::get_project(conn, val) {
        return Ok(Some(proj.id));
    }
    let projects = repository::list_projects(conn)?;
    if let Some(by_name) = projects
        .into_iter()
        .find(|p| p.name.eq_ignore_ascii_case(val))
    {
        return Ok(Some(by_name.id));
    }
    Err(format!("Project '{val}' not found"))
}

pub fn validate_proposal_payload(
    conn: &Connection,
    tool_name: &str,
    raw_args: Value,
) -> Result<(String, String), String> {
    match tool_name {
        "propose_create_task" => {
            let mut args: ProposeCreateTaskArgs = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid create_task arguments: {e}"))?;
            let title = args.title.trim();
            if title.is_empty() {
                return Err("Task title cannot be empty".into());
            }
            if let Some(ref p) = args.priority {
                if !matches!(p.as_str(), "low" | "normal" | "high") {
                    return Err(format!("Invalid priority '{p}'"));
                }
            }
            args.project_id = resolve_project_id(conn, args.project_id.as_deref())?;
            let summary = format!("Create task \"{}\"", title);
            let canonical = serde_json::to_string(&args).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        "propose_update_task" => {
            let args: ProposeUpdateTaskArgs = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid update_task arguments: {e}"))?;
            let existing = repository::get_task(conn, &args.id)?;
            if let Some(ref t) = args.title {
                if t.trim().is_empty() {
                    return Err("Task title cannot be empty".into());
                }
            }
            if let Some(ref p) = args.priority {
                if !matches!(p.as_str(), "low" | "normal" | "high") {
                    return Err(format!("Invalid priority '{p}'"));
                }
            }
            if let Some(ref s) = args.status {
                if !matches!(s.as_str(), "pending" | "in_progress" | "completed") {
                    return Err(format!("Invalid task status '{s}'"));
                }
            }
            if let Some(ref pid) = args.project_id {
                if !pid.trim().is_empty() {
                    let _ = repository::get_project(conn, pid)?;
                }
            }
            let summary = format!("Update task \"{}\"", existing.title);
            let canonical = serde_json::to_string(&args).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        "propose_complete_task" => {
            let args: ProposeCompleteTaskArgs = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid complete_task arguments: {e}"))?;
            let existing = repository::get_task(conn, &args.id)?;
            let summary = format!("Complete task \"{}\"", existing.title);
            let canonical = serde_json::to_string(&args).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        "propose_create_event" => {
            let args: ProposeCreateEventArgs = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid create_event arguments: {e}"))?;
            let title = args.title.trim();
            if title.is_empty() {
                return Err("Event title cannot be empty".into());
            }
            if args.start_at.trim().is_empty() {
                return Err("Event start time cannot be empty".into());
            }
            if let Some(ref end) = args.end_at {
                if !end.trim().is_empty() && end.as_str() < args.start_at.as_str() {
                    return Err("Event end time cannot be earlier than start time".into());
                }
            }
            if let Some(ref et) = args.event_type {
                if !matches!(et.as_str(), "meeting" | "lecture" | "focus" | "reminder") {
                    return Err(format!("Invalid event type '{et}'"));
                }
            }
            if let Some(ref pid) = args.project_id {
                if !pid.trim().is_empty() {
                    let _ = repository::get_project(conn, pid)?;
                }
            }
            let summary = format!("Schedule event \"{}\" at {}", title, args.start_at);
            let canonical = serde_json::to_string(&args).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        "propose_create_note" => {
            let args: ProposeCreateNoteArgs = serde_json::from_value(raw_args)
                .map_err(|e| format!("Invalid create_note arguments: {e}"))?;
            let title = args.title.trim();
            if title.is_empty() {
                return Err("Note title cannot be empty".into());
            }
            if let Some(ref pid) = args.project_id {
                if !pid.trim().is_empty() {
                    let _ = repository::get_project(conn, pid)?;
                }
            }
            let summary = format!("Create note \"{}\"", title);
            let canonical = serde_json::to_string(&args).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        "propose_create_file"
        | "propose_edit_file"
        | "propose_rename_file"
        | "propose_move_file"
        | "propose_delete_file" => {
            let (payload, summary) =
                crate::local_files::validate_file_proposal(conn, tool_name, &raw_args)?;
            let canonical = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        "propose_add_expense" => {
            let amount = raw_args.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let desc = raw_args.get("description").and_then(|v| v.as_str()).unwrap_or("").trim();
            let curr = crate::finance::normalize_currency(raw_args.get("currency").and_then(|v| v.as_str()));
            if amount <= 0.0 || desc.is_empty() {
                return Err("Expense requires a positive amount and description.".into());
            }
            let summary = format!("Add expense: {curr} {amount:.2} — {desc}");
            let canonical = serde_json::to_string(&raw_args).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        "propose_record_income" => {
            let amount = raw_args.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let desc = raw_args.get("description").and_then(|v| v.as_str()).unwrap_or("").trim();
            let curr = crate::finance::normalize_currency(raw_args.get("currency").and_then(|v| v.as_str()));
            if amount <= 0.0 || desc.is_empty() {
                return Err("Income requires a positive amount and description.".into());
            }
            let summary = format!("Record income: {curr} {amount:.2} — {desc}");
            let canonical = serde_json::to_string(&raw_args).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        "propose_create_upcoming_expense" => {
            let amount = raw_args.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let desc = raw_args.get("description").and_then(|v| v.as_str()).unwrap_or("").trim();
            let curr = crate::finance::normalize_currency(raw_args.get("currency").and_then(|v| v.as_str()));
            if amount <= 0.0 || desc.is_empty() {
                return Err("Upcoming expense requires a positive amount and description.".into());
            }
            let summary = format!("Schedule upcoming expense: {curr} {amount:.2} — {desc}");
            let canonical = serde_json::to_string(&raw_args).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        "propose_create_loan" => {
            let amount = raw_args.get("principalAmount").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let party = raw_args.get("counterparty").and_then(|v| v.as_str()).unwrap_or("").trim();
            let dir = raw_args.get("direction").and_then(|v| v.as_str()).unwrap_or("owed_by_me");
            let curr = crate::finance::normalize_currency(raw_args.get("currency").and_then(|v| v.as_str()));
            if amount <= 0.0 || party.is_empty() {
                return Err("Loan requires a positive amount and counterparty.".into());
            }
            let summary = format!("Create loan ({dir}): {curr} {amount:.2} — {party}");
            let canonical = serde_json::to_string(&raw_args).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        "propose_record_loan_repayment" => {
            let amount = raw_args.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let loan_id = raw_args.get("loanId").and_then(|v| v.as_str()).unwrap_or("").trim();
            if amount <= 0.0 || loan_id.is_empty() {
                return Err("Repayment requires a valid loanId and positive amount.".into());
            }
            let summary = format!("Record loan repayment: {amount:.2} on loan {loan_id}");
            let canonical = serde_json::to_string(&raw_args).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        "propose_categorize_transaction" => {
            let id = raw_args.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
            let cat = raw_args.get("category").and_then(|v| v.as_str()).unwrap_or("").trim();
            if id.is_empty() || cat.is_empty() {
                return Err("Categorization requires transaction id and category.".into());
            }
            let summary = format!("Categorize transaction {id} as \"{cat}\"");
            let canonical = serde_json::to_string(&raw_args).map_err(|e| e.to_string())?;
            Ok((canonical, summary))
        }
        _ => Err(format!("Tool '{tool_name}' is not a valid proposal tool")),
    }
}

pub fn create_validated_proposal(
    conn: &Connection,
    conversation_id: &str,
    tool_name: &str,
    raw_args: Value,
) -> Result<AiProposal, String> {
    let (canonical_json, summary) = validate_proposal_payload(conn, tool_name, raw_args)?;
    let pending = repository::list_ai_proposals(conn, Some("pending"))?;
    if let Some(existing) = pending.into_iter().find(|p| {
        p.conversation_id == conversation_id
            && p.tool_name == tool_name
            && p.arguments_json == canonical_json
    }) {
        return Ok(existing);
    }
    repository::create_ai_proposal(conn, conversation_id, tool_name, &canonical_json, &summary)
}

pub fn execute_approved_proposal(conn: &Connection, proposal: &AiProposal) -> Result<(), String> {
    let args_val: Value = serde_json::from_str(&proposal.arguments_json)
        .map_err(|e| format!("Corrupted proposal payload: {e}"))?;

    // Re-validate at approval time before mutating
    let _ = validate_proposal_payload(conn, &proposal.tool_name, args_val.clone())?;

    match proposal.tool_name.as_str() {
        "propose_create_task" => {
            let args: ProposeCreateTaskArgs =
                serde_json::from_value(args_val).map_err(|e| e.to_string())?;
            repository::create_task(
                conn,
                CreateTaskInput {
                    project_id: args.project_id,
                    title: args.title,
                    description: args.description,
                    category: args.category,
                    priority: args.priority,
                    due_at: args.due_at,
                },
            )?;
            Ok(())
        }
        "propose_update_task" => {
            let args: ProposeUpdateTaskArgs =
                serde_json::from_value(args_val).map_err(|e| e.to_string())?;
            repository::update_task(
                conn,
                UpdateTaskInput {
                    id: args.id,
                    project_id: args.project_id.map(Some),
                    title: args.title,
                    description: args.description,
                    category: args.category,
                    priority: args.priority,
                    status: args.status,
                    due_at: args.due_at.map(Some),
                },
            )?;
            Ok(())
        }
        "propose_complete_task" => {
            let args: ProposeCompleteTaskArgs =
                serde_json::from_value(args_val).map_err(|e| e.to_string())?;
            repository::update_task(
                conn,
                UpdateTaskInput {
                    id: args.id,
                    project_id: None,
                    title: None,
                    description: None,
                    category: None,
                    priority: None,
                    status: Some("completed".into()),
                    due_at: None,
                },
            )?;
            Ok(())
        }
        "propose_create_event" => {
            let args: ProposeCreateEventArgs =
                serde_json::from_value(args_val).map_err(|e| e.to_string())?;
            repository::create_event(
                conn,
                CreateEventInput {
                    title: args.title,
                    description: args.description,
                    start_at: args.start_at,
                    end_at: args.end_at,
                    location: args.location,
                    event_type: args.event_type,
                    event_kind: None,
                    availability: None,
                    all_day: None,
                    project_id: args.project_id,
                },
            )?;
            Ok(())
        }
        "propose_create_note" => {
            let args: ProposeCreateNoteArgs =
                serde_json::from_value(args_val).map_err(|e| e.to_string())?;
            repository::create_note(
                conn,
                CreateNoteInput {
                    title: args.title,
                    content: args.content,
                    folder: args.folder,
                    pinned: args.pinned,
                    project_id: args.project_id,
                },
            )?;
            Ok(())
        }
        "propose_create_file"
        | "propose_edit_file"
        | "propose_rename_file"
        | "propose_move_file"
        | "propose_delete_file" => {
            crate::local_files::execute_file_proposal(conn, &proposal.tool_name, &args_val)
        }
        "propose_add_expense" => {
            crate::finance::create_transaction(
                conn,
                crate::finance::CreateTransactionInput {
                    account_id: None,
                    tx_type: "expense".into(),
                    amount: args_val.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    currency: args_val.get("currency").and_then(|v| v.as_str()).map(String::from),
                    category: args_val.get("category").and_then(|v| v.as_str()).map(String::from),
                    description: args_val.get("description").and_then(|v| v.as_str()).unwrap_or("Expense").to_string(),
                    entity: args_val.get("entity").and_then(|v| v.as_str()).map(String::from),
                    tx_date: args_val.get("txDate").and_then(|v| v.as_str()).map(String::from),
                    status: Some("completed".into()),
                    is_recurring: args_val.get("isRecurring").and_then(|v| v.as_bool()),
                    recurring_interval: Some("monthly".into()),
                },
            )?;
            Ok(())
        }
        "propose_record_income" => {
            crate::finance::create_transaction(
                conn,
                crate::finance::CreateTransactionInput {
                    account_id: None,
                    tx_type: "income".into(),
                    amount: args_val.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    currency: args_val.get("currency").and_then(|v| v.as_str()).map(String::from),
                    category: args_val.get("category").and_then(|v| v.as_str()).map(String::from),
                    description: args_val.get("description").and_then(|v| v.as_str()).unwrap_or("Income").to_string(),
                    entity: args_val.get("entity").and_then(|v| v.as_str()).map(String::from),
                    tx_date: args_val.get("txDate").and_then(|v| v.as_str()).map(String::from),
                    status: Some("completed".into()),
                    is_recurring: Some(false),
                    recurring_interval: None,
                },
            )?;
            Ok(())
        }
        "propose_create_upcoming_expense" => {
            crate::finance::create_transaction(
                conn,
                crate::finance::CreateTransactionInput {
                    account_id: None,
                    tx_type: "expense".into(),
                    amount: args_val.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    currency: args_val.get("currency").and_then(|v| v.as_str()).map(String::from),
                    category: args_val.get("category").and_then(|v| v.as_str()).map(String::from),
                    description: args_val.get("description").and_then(|v| v.as_str()).unwrap_or("Upcoming expense").to_string(),
                    entity: args_val.get("entity").and_then(|v| v.as_str()).map(String::from),
                    tx_date: args_val.get("txDate").and_then(|v| v.as_str()).map(String::from),
                    status: Some("pending".into()),
                    is_recurring: args_val.get("isRecurring").and_then(|v| v.as_bool()),
                    recurring_interval: Some("monthly".into()),
                },
            )?;
            Ok(())
        }
        "propose_create_loan" => {
            crate::finance::create_loan(
                conn,
                crate::finance::CreateLoanInput {
                    direction: args_val.get("direction").and_then(|v| v.as_str()).unwrap_or("owed_by_me").to_string(),
                    counterparty: args_val.get("counterparty").and_then(|v| v.as_str()).unwrap_or("Unknown").to_string(),
                    principal_amount: args_val.get("principalAmount").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    remaining_amount: None,
                    currency: args_val.get("currency").and_then(|v| v.as_str()).map(String::from),
                    due_date: args_val.get("dueDate").and_then(|v| v.as_str()).map(String::from),
                    entity: args_val.get("entity").and_then(|v| v.as_str()).map(String::from),
                    notes: args_val.get("notes").and_then(|v| v.as_str()).map(String::from),
                },
            )?;
            Ok(())
        }
        "propose_record_loan_repayment" => {
            crate::finance::record_loan_repayment(
                conn,
                crate::finance::RecordRepaymentInput {
                    loan_id: args_val.get("loanId").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    amount: args_val.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    account_id: None,
                    tx_date: args_val.get("txDate").and_then(|v| v.as_str()).map(String::from),
                    notes: args_val.get("notes").and_then(|v| v.as_str()).map(String::from),
                },
            )?;
            Ok(())
        }
        "propose_categorize_transaction" => {
            crate::finance::update_transaction(
                conn,
                crate::finance::UpdateTransactionInput {
                    id: args_val.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    category: args_val.get("category").and_then(|v| v.as_str()).map(String::from),
                    description: None,
                    entity: None,
                    status: None,
                    tx_date: None,
                    amount: None,
                },
            )?;
            Ok(())
        }
        other => Err(format!("Unsupported proposal tool '{other}'")),
    }
}
