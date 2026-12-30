use crate::models::AiMessage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntelligenceMode {
    Auto,
    Quick,
    Balanced,
    Deep,
}

impl IntelligenceMode {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_lowercase).as_deref() {
            Some("quick") => Self::Quick,
            Some("balanced") => Self::Balanced,
            Some("deep") => Self::Deep,
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Quick => "quick",
            Self::Balanced => "balanced",
            Self::Deep => "deep",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedMode {
    Quick,
    Balanced,
    Deep,
}

impl ResolvedMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quick => "quick",
            Self::Balanced => "balanced",
            Self::Deep => "deep",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ModeBudget {
    pub num_ctx: i32,
    pub chat_num_predict: i32,
    pub tool_num_predict: i32,
    pub temperature: f32,
    pub history_limit: usize,
    pub max_tool_rounds: usize,
    pub timeout_secs: u64,
}

pub fn budget_for_mode(mode: ResolvedMode) -> ModeBudget {
    match mode {
        ResolvedMode::Quick => ModeBudget {
            num_ctx: 4096,
            chat_num_predict: 1024,
            tool_num_predict: 1280,
            temperature: 0.5,
            history_limit: 4,
            max_tool_rounds: 2,
            timeout_secs: 35,
        },
        ResolvedMode::Balanced => ModeBudget {
            num_ctx: 6144,
            chat_num_predict: 1024,
            tool_num_predict: 1536,
            temperature: 0.65,
            history_limit: 8,
            max_tool_rounds: 3,
            timeout_secs: 60,
        },
        ResolvedMode::Deep => ModeBudget {
            num_ctx: 8192,
            chat_num_predict: 2048,
            tool_num_predict: 3072,
            temperature: 0.7,
            history_limit: 12,
            max_tool_rounds: 4,
            timeout_secs: 120,
        },
    }
}

pub fn classify_complexity(
    message: &str,
    intent: AiIntent,
    recent_history: &[AiMessage],
    requested_mode: IntelligenceMode,
) -> ResolvedMode {
    match requested_mode {
        IntelligenceMode::Quick => return ResolvedMode::Quick,
        IntelligenceMode::Balanced => return ResolvedMode::Balanced,
        IntelligenceMode::Deep => return ResolvedMode::Deep,
        IntelligenceMode::Auto => {}
    }

    let lower = message.trim().to_lowercase();
    let word_count = lower.split_whitespace().count();

    let deep_markers = [
        "strategy",
        "execution strategy",
        "business plan",
        "roadmap",
        "tradeoff",
        "trade-off",
        "compare ",
        "comparison",
        "analyze ",
        "analyse ",
        "analysis",
        "break down",
        "two-week",
        "long-term",
        "audit ",
        "synthesize",
        "prioritize my entire",
        "multi-step",
    ];
    if deep_markers.iter().any(|m| lower.contains(m)) {
        return ResolvedMode::Deep;
    }

    // Multi-domain synthesis check
    let mut domain_hits = 0_usize;
    for domain_kws in [
        &["task", "tasks", "todo", "overdue"][..],
        &["calendar", "meeting", "meetings", "schedule", "event"][..],
        &["project", "projects", "milestone", "milestones"][..],
        &["note", "notes"][..],
        &["drive", "file", "files", "folder"][..],
    ] {
        if domain_kws.iter().any(|k| lower.contains(k)) {
            domain_hits += 1;
        }
    }
    if domain_hits >= 3 || (domain_hits >= 2 && word_count >= 24) {
        return ResolvedMode::Deep;
    }

    let dependency_markers = ["before ", "after ", "based on", "depends on", "if ", "and also "];
    let has_dependencies = dependency_markers.iter().any(|m| lower.contains(m));
    if has_dependencies && word_count >= 28 {
        return ResolvedMode::Deep;
    }

    match intent {
        AiIntent::GeneralConversation => {
            if word_count >= 35 {
                ResolvedMode::Balanced
            } else {
                ResolvedMode::Quick
            }
        }
        AiIntent::ActionRequest => {
            // Compound multi-action or dependency-heavy action -> Balanced/Deep; single action -> Quick
            let action_conjunctions =
                (lower.contains(" and ") && (lower.contains("remind") || lower.contains("task") || lower.contains("event")))
                    || domain_hits >= 2;
            if action_conjunctions && word_count >= 16 {
                ResolvedMode::Balanced
            } else if !is_self_contained_action(message) && !recent_history.is_empty() && domain_hits >= 2 {
                ResolvedMode::Balanced
            } else {
                ResolvedMode::Quick
            }
        }
        AiIntent::ProductivityQuery => ResolvedMode::Balanced,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiIntent {
    /// General chat, greetings, brainstorming, explanations — no NEXUS tools needed.
    GeneralConversation,
    /// Questions about tasks, schedule, projects, milestones, notes, or follow-ups — read-only context + read-only tools.
    ProductivityQuery,
    /// Explicit requests to create, update, complete, or schedule something in NEXUS — context + read-only + proposal tools.
    ActionRequest,
}

const PRODUCTIVITY_KEYWORDS: &[&str] = &[
    "task",
    "tasks",
    "todo",
    "to-do",
    "deadline",
    "deadlines",
    "due",
    "overdue",
    "schedule",
    "calendar",
    "event",
    "events",
    "meeting",
    "meetings",
    "vacation",
    "holiday",
    "trip",
    "how long is",
    "when does",
    "days until",
    "end date",
    "project",
    "projects",
    "milestone",
    "milestones",
    "note",
    "notes",
    "today",
    "tomorrow",
    "this week",
    "my week",
    "agenda",
    "plan my",
    "my day",
    "my work",
    "focus on",
    "focus today",
    "focus tomorrow",
    "should i focus",
    "should i prioritize",
    "should i work on",
    "work or",
    "client work",
    "designing",
    "which task",
    "more urgent",
    "urgent",
    "prioritize",
    "priority",
    "falling behind",
    "behind on",
    "conflict",
    "clash",
    "overlap",
    "pending",
    "progress",
    "active project",
    "upcoming",
    "google calendar",
    "google tasks",
    "free",
    "busy",
    "available",
    "availability",
    "open slot",
    "time slot",
    "what's on",
    "whats on",
    "anything on",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "this morning",
    "this afternoon",
    "this evening",
    "tonight",
    "next week",
    "weekend",
    "drive",
    "google drive",
    "folder",
    "assignment",
    "assignments",
    "group project",
    "submission",
    "report",
    "file",
    "files",
    "local file",
    "local files",
    "documents",
    "search karo",
    "read file",
    "summarize file",
    "list files",
    "aaj kya important",
    "kya important hai",
    "kal ke",
    "aaj ke",
    "aaj ki",
    "kal ki",
    "mera schedule",
    "meri meetings",
    "pending kaam",
    "kaam pending",
    "tasks bata",
    "meetings bata",
];

const ACTION_PHRASES: &[&str] = &[
    "remind me",
    "create a task",
    "create task",
    "add a task",
    "add task",
    "new task",
    "mark ",
    "complete task",
    "complete the task",
    "mark as complete",
    "mark task complete",
    "finish task",
    "update task",
    "update the task",
    "change task",
    "reschedule",
    "schedule a ",
    "schedule an ",
    "fix a meeting",
    "fix meeting",
    "arrange a meeting",
    "set up a meeting",
    "book a ",
    "create an event",
    "create event",
    "create a calendar event",
    "create calendar event",
    "add an event",
    "add event",
    "add a calendar event",
    "add calendar event",
    "i have a meeting",
    "i have an appointment",
    "save a note",
    "save note",
    "create a note",
    "create note",
    "take a note",
    "jot down",
    "save this idea",
    "delete ",
    "remove ",
    "cancel ",
    "edit ",
    "rename ",
    "add my ",
    "put on my calendar",
    "add to the calendar",
    "add to my calendar",
    "calendar me",
    "task me",
    "note me",
    "daal",
    "save kar",
    "karle",
    "kar do",
    "baje",
    "create a project",
    "create project",
    "update project",
    "add a milestone",
    "create milestone",
    "complete milestone",
    "create a folder",
    "create folder",
    "upload ",
    "rename ",
    "move ",
    "yaad dilana",
    "yaad dila",
    "remind kar",
    "reminder laga",
    "note bana",
    "task bana",
    "tasks bana",
    "event bana",
    "events bana",
    "calendar mein bhi",
    "calendar me bhi",
    "mention karo",
    "mention kar",
    "calendar me mention",
    "calendar mein mention",
    "create file",
    "create a file",
    "new file",
    "new text file",
    "file banao",
    "file bana",
    "edit file",
    "update file",
    "delete file",
    "move file",
    "rename file",
    "changes kar do",
];

/// Returns true when the current message is a self-contained action request
/// (with its own explicit action verb/object) rather than a short follow-up
/// clarification like "4:30 PM?" or pronoun reference like "Pehle ise calendar me save karle".
pub fn is_self_contained_action(message: &str) -> bool {
    let lower = message.trim().to_lowercase();
    let reference_markers = [
        " ise ",
        "usko",
        "unko",
        "inhe",
        "wahi",
        "wohi",
        "dono",
        "same",
        "these",
        "those",
        "both",
        " bhi ",
        " it ",
        " that ",
        " this ",
        "them",
        "above",
    ];
    if lower.starts_with("ise ")
        || lower.ends_with(" it")
        || lower.ends_with(" bhi")
        || reference_markers.iter().any(|m| lower.contains(m))
    {
        return false;
    }
    contains_any(&lower, ACTION_PHRASES)
}

const FOLLOWUP_MARKERS: &[&str] = &[
    "which one",
    "what about",
    "tell me more",
    "more about",
    "the first one",
    "the second one",
    "that one",
    "those",
    "prioritize",
    "should i do first",
    "start with",
    "elaborate",
    "wahi",
    "wohi",
    "dono",
    "usko",
    "unko",
    "plan",
    "kaise",
    "kab",
];

fn has_explicit_time(lower: &str) -> bool {
    // Matches "3 pm", "3pm", "15:00", "at 7", "7:30", or time-of-day words
    let bytes = lower.as_bytes();
    let has_clock_digit = bytes.windows(2).any(|w| {
        w[0].is_ascii_digit() && (w[1] == b':' || w[1] == b'a' || w[1] == b'p')
    }) || lower.contains(" am")
        || lower.contains(" pm")
        || lower.contains("at 1")
        || lower.contains("at 2")
        || lower.contains("at 3")
        || lower.contains("at 4")
        || lower.contains("at 5")
        || lower.contains("at 6")
        || lower.contains("at 7")
        || lower.contains("at 8")
        || lower.contains("at 9");

    has_clock_digit
        || lower.contains("morning")
        || lower.contains("afternoon")
        || lower.contains("evening")
        || lower.contains("tonight")
        || lower.contains("noon")
        || lower.contains("midnight")
        || lower.contains("subah")
        || lower.contains("dopahar")
        || lower.contains("shaam")
        || lower.contains("raat")
        || lower.contains("baje")
}

/// If the user asks "Remind me to ..." without specifying a time, returns a
/// natural clarification question instead of letting the model invent OS reminders
/// or guess a time. Returns `None` when a time is provided or it's not a reminder.
pub fn missing_reminder_time_clarification(message: &str) -> Option<String> {
    let lower = message.trim().to_lowercase();
    let is_reminder = lower.starts_with("remind me")
        || lower.starts_with("please remind me")
        || lower.contains("set a reminder")
        || lower.contains("set reminder")
        || lower.contains("yaad dilana")
        || lower.contains("yaad dila");

    if !is_reminder || has_explicit_time(&lower) {
        return None;
    }

    if lower.contains("today") {
        Some("Sure! What time today should I remind you?".to_string())
    } else if lower.contains("tomorrow") {
        Some("Sure! What time tomorrow should I remind you?".to_string())
    } else {
        Some("Sure! What time should I remind you?".to_string())
    }
}

fn contains_any(haystack_lower: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack_lower.contains(n))
}

/// Classifies the user's message into GeneralConversation, ProductivityQuery, or ActionRequest,
/// taking recent conversation history into account for follow-up questions.
pub fn classify_intent(message: &str, recent_history: &[AiMessage]) -> AiIntent {
    let lower = message.trim().to_lowercase();
    if lower.is_empty() {
        return AiIntent::GeneralConversation;
    }

    // Explicit action requests (unless purely a question about how/whether something is scheduled)
    let is_question = lower.ends_with('?')
        && (lower.starts_with("what ")
            || lower.starts_with("which ")
            || lower.starts_with("when ")
            || lower.starts_with("do i ")
            || lower.starts_with("how "));

    if !is_question && contains_any(&lower, ACTION_PHRASES) {
        return AiIntent::ActionRequest;
    }

    // If the assistant just asked for clarification to complete an action (time, duration, title, or details),
    // keep the follow-up in ActionRequest BEFORE falling back to ProductivityQuery or GeneralConversation.
    if let Some(last_assistant) = recent_history.iter().rev().find(|m| m.role == "assistant") {
        let la = last_assistant.content.to_lowercase();
        let asked_for_action_details = (la.contains("what time")
            || la.contains("kis time")
            || la.contains("kitne baje")
            || la.contains("kya event")
            || la.contains("how long")
            || la.contains("duration")
            || la.contains("end time")
            || la.contains("what date")
            || la.contains("which date")
            || la.contains("title")
            || la.contains("start time")
            || la.contains("which event")
            || la.contains("which task"))
            && (la.contains("remind")
                || la.contains("calendar")
                || la.contains("event")
                || la.contains("schedule")
                || la.contains("task"));
        if asked_for_action_details && !is_question {
            return AiIntent::ActionRequest;
        }
    }

    if contains_any(&lower, PRODUCTIVITY_KEYWORDS) {
        return AiIntent::ProductivityQuery;
    }

    // Check if this is a follow-up to a recent productivity/action turn in the same conversation
    if contains_any(&lower, FOLLOWUP_MARKERS) {
        let had_productivity_context = recent_history
            .iter()
            .rev()
            .take(6)
            .any(|m| {
                let hist_lower = m.content.to_lowercase();
                contains_any(&hist_lower, PRODUCTIVITY_KEYWORDS)
                    || contains_any(&hist_lower, ACTION_PHRASES)
            });
        if had_productivity_context {
            return AiIntent::ProductivityQuery;
        }
    }

    AiIntent::GeneralConversation
}
