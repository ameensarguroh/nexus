use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub description: String,
    pub phase: String,
    pub status: String,   // "Planning" | "Active" | "On Hold" | "Completed"
    pub priority: String, // "low" | "normal" | "high"
    pub start_date: Option<String>,
    pub target_deadline: Option<String>,
    pub color: String,
    pub archived: bool,
    pub total_tasks: i64,
    pub completed_tasks: i64,
    pub total_milestones: i64,
    pub completed_milestones: i64,
    pub progress: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProjectInput {
    pub name: String,
    pub description: Option<String>,
    pub phase: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub start_date: Option<String>,
    pub target_deadline: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProjectInput {
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub phase: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub start_date: Option<Option<String>>,
    pub target_deadline: Option<Option<String>>,
    pub color: Option<String>,
    pub archived: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMilestone {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub completed: bool,
    pub due_at: Option<String>,
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateMilestoneInput {
    pub project_id: String,
    pub title: String,
    pub due_at: Option<String>,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMilestoneInput {
    pub id: String,
    pub title: Option<String>,
    pub completed: Option<bool>,
    pub due_at: Option<Option<String>>,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub title: String,
    pub description: String,
    pub category: String,
    pub priority: String, // "low" | "normal" | "high"
    pub status: String,   // "pending" | "completed"
    pub due_at: Option<String>,
    pub completed_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskInput {
    pub project_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub priority: Option<String>,
    pub due_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTaskInput {
    pub id: String,
    pub project_id: Option<Option<String>>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
    pub priority: Option<String>,
    pub status: Option<String>,
    pub due_at: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    pub id: String,
    pub title: String,
    pub description: String,
    pub start_at: String,
    pub end_at: Option<String>,
    pub location: String,
    pub event_type: String, // "meeting" | "lecture" | "focus" | "reminder" | "vacation" | "leave" | "travel" | "exam" | "availability"
    pub event_kind: String, // "single" | "duration"
    pub availability: String, // "busy" | "free" | "out_of_office"
    pub all_day: bool,
    pub project_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateEventInput {
    pub title: String,
    pub description: Option<String>,
    pub start_at: String,
    pub end_at: Option<String>,
    pub location: Option<String>,
    pub event_type: Option<String>,
    #[serde(default)]
    pub event_kind: Option<String>,
    #[serde(default)]
    pub availability: Option<String>,
    #[serde(default)]
    pub all_day: Option<bool>,
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEventInput {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub start_at: Option<String>,
    pub end_at: Option<Option<String>>,
    pub location: Option<String>,
    pub event_type: Option<String>,
    #[serde(default)]
    pub event_kind: Option<String>,
    #[serde(default)]
    pub availability: Option<String>,
    #[serde(default)]
    pub all_day: Option<bool>,
    pub project_id: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content: String,
    pub folder: String,
    pub pinned: bool,
    pub project_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateNoteInput {
    pub title: String,
    pub content: Option<String>,
    pub folder: Option<String>,
    pub pinned: Option<bool>,
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateNoteInput {
    pub id: String,
    pub title: Option<String>,
    pub content: Option<String>,
    pub folder: Option<String>,
    pub pinned: Option<bool>,
    pub project_id: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityLogEntry {
    pub id: String,
    pub action: String,
    pub entity_type: String,
    pub entity_title: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardOverview {
    pub deadlines_today: i64,
    pub pending_tasks_count: i64,
    pub meetings_today: i64,
    pub pending_works: Vec<Task>,
    pub today_events: Vec<CalendarEvent>,
    pub recent_activity: Vec<ActivityLogEntry>,
    pub tasks: Vec<Task>,
    pub projects: Vec<Project>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiHealth {
    pub state: String, // "starting" | "ready" | "reconnecting" | "unavailable"
    pub provider: String,
    pub reachable: bool,
    pub endpoint: String,
    pub default_model: String,
    pub deep_model: String,
    pub model_available: bool,
    pub available_models: Vec<String>,
    pub api_key_configured: bool,
    pub api_key_masked: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConfig {
    pub provider: String,
    pub api_key_configured: bool,
    pub api_key_masked: Option<String>,
    pub fast_model: String,
    pub deep_model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConversation {
    pub id: String,
    pub title: String,
    pub model: String,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiMessage {
    pub id: String,
    pub conversation_id: String,
    pub role: String, // "system" | "user" | "assistant"
    pub content: String,
    pub model: Option<String>,
    pub parent_message_id: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiOperationRecord {
    pub id: String,
    pub idempotency_key: String,
    pub conversation_id: Option<String>,
    pub request_id: Option<String>,
    pub action_type: String,
    pub entity_type: String,
    pub entity_id: Option<String>,
    pub status: String,
    pub sync_status: String,
    pub summary: String,
    pub error_message: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProposal {
    pub id: String,
    pub conversation_id: String,
    pub tool_name: String,
    pub arguments_json: String,
    pub summary: String,
    pub status: String, // "pending" | "approved" | "rejected" | "executed" | "failed"
    pub error_message: Option<String>,
    pub created_at: String,
    pub resolved_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendAiMessageResult {
    pub conversation: AiConversation,
    pub user_message: AiMessage,
    pub assistant_message: AiMessage,
    pub proposals: Vec<AiProposal>,
    pub executed_actions: Vec<crate::ai::tools::ExecutedAiAction>,
    pub resolved_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserProfile {
    pub id: String,
    pub preferred_name: String,
    pub work_context: String,
    pub goals_priorities: String,
    pub interests: String,
    pub preferred_language: String,
    pub personal_preferences: String,
    pub additional_context: String,
    pub enabled: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveUserProfileInput {
    pub preferred_name: String,
    pub work_context: String,
    pub goals_priorities: String,
    pub interests: String,
    pub preferred_language: String,
    pub personal_preferences: String,
    pub additional_context: String,
    pub enabled: bool,
}
