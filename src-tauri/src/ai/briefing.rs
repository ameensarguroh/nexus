use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, Timelike};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::ai::context::build_user_profile_block;
use crate::db::repository;
use crate::models::{CalendarEvent, Note, Project, ProjectMilestone, Task};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingSuggestion {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub action_label: String,
    pub target_section: String, // "tasks" | "calendar" | "projects" | "notes" | "ai"
    pub priority: String,       // "high" | "normal"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardBriefing {
    pub paragraphs: Vec<String>,
    pub suggestions: Vec<BriefingSuggestion>,
    pub greeting_period: String,
    pub local_date: String,
    pub generated_at: String,
    pub source: String, // "ai" | "cache" | "fallback"
    pub fingerprint: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TaskTiming {
    pub task: Task,
    pub minutes_remaining: Option<i64>,
    pub due_label: String,
    pub urgency_rank: i32, // lower = more urgent
}

#[derive(Debug, Clone)]
pub struct ProjectDigest {
    pub project: Project,
    pub has_description: bool,
    pub pending_milestones: Vec<ProjectMilestone>,
    pub completed_milestones_count: usize,
    pub linked_pending_tasks: Vec<Task>,
    pub linked_notes_count: usize,
}

#[derive(Debug, Clone)]
pub struct BriefingAnalysis {
    pub now: DateTime<Local>,
    pub local_date: String,
    pub tomorrow_date: String,
    pub greeting_period: String,
    pub greeting_label: String,
    pub user_name: String,
    pub preferred_language: String,
    pub overdue_tasks: Vec<TaskTiming>,
    pub due_today_tasks: Vec<TaskTiming>,
    pub due_tomorrow_tasks: Vec<TaskTiming>,
    pub upcoming_tasks: Vec<TaskTiming>,
    pub other_pending_tasks: Vec<TaskTiming>,
    pub projects: Vec<ProjectDigest>,
    pub today_events: Vec<CalendarEvent>,
    pub tomorrow_events: Vec<CalendarEvent>,
    pub next_event: Option<(CalendarEvent, Option<i64>)>,
    pub has_calendar_data: bool,
    pub calendar_sync_connected: bool,
    pub tasks_sync_connected: bool,
    pub recent_notes: Vec<Note>,
    pub profile_block: Option<String>,
    pub recent_chat_snippet: String,
    pub fingerprint: String,
}

pub fn greeting_for_hour(hour: u32) -> (&'static str, &'static str) {
    match hour {
        4..=11 => ("morning", "Good Morning"),
        12..=16 => ("afternoon", "Good Afternoon"),
        17..=20 => ("evening", "Good Evening"),
        _ => ("night", "Good Night"),
    }
}

fn parse_local_datetime(raw: &str) -> Option<(NaiveDate, Option<NaiveDateTime>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        let local_dt = dt.with_timezone(&Local).naive_local();
        return Some((local_dt.date(), Some(local_dt)));
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S") {
        return Some((ndt.date(), Some(ndt)));
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S") {
        return Some((ndt.date(), Some(ndt)));
    }
    if let Some(date_str) = trimmed.get(0..10) {
        if let Ok(d) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
            return Some((d, None));
        }
    }
    None
}

fn format_remaining_duration(mins: i64) -> String {
    if mins < 0 {
        let abs = -mins;
        if abs >= 1440 {
            let days = abs / 1440;
            format!("{}d overdue", days)
        } else if abs >= 60 {
            format!("{}h overdue", abs / 60)
        } else {
            format!("{}m overdue", abs.max(1))
        }
    } else if mins < 60 {
        format!("in {}m", mins.max(1))
    } else if mins < 1440 {
        let h = mins / 60;
        let m = mins % 60;
        if m >= 15 {
            format!("in {}h {}m", h, m)
        } else {
            format!("in {}h", h)
        }
    } else {
        let days = mins / 1440;
        format!("in {}d", days)
    }
}

pub fn build_briefing_analysis(
    conn: &Connection,
    now: DateTime<Local>,
) -> Result<BriefingAnalysis, String> {
    let local_naive = now.naive_local();
    let today = local_naive.date();
    let local_date = today.format("%Y-%m-%d").to_string();
    let (greeting_period, greeting_label) = greeting_for_hour(now.hour());

    let profile = repository::get_user_profile(conn)?;
    let user_name = if profile.enabled && !profile.preferred_name.trim().is_empty() {
        profile.preferred_name.trim().to_string()
    } else {
        "there".to_string()
    };
    let preferred_language = if profile.enabled && !profile.preferred_language.trim().is_empty() {
        profile.preferred_language.trim().to_string()
    } else {
        "English".to_string()
    };
    let profile_block = build_user_profile_block(conn)?;

    let all_tasks = repository::list_tasks(conn)?;
    let all_projects = repository::list_projects(conn)?;
    let all_milestones = repository::list_milestones(conn, None)?;
    let all_events = repository::list_events(conn)?;
    let all_notes = repository::list_notes(conn)?;

    let mut overdue_tasks = Vec::new();
    let mut due_today_tasks = Vec::new();
    let mut upcoming_tasks = Vec::new();
    let mut other_pending_tasks = Vec::new();

    for task in all_tasks.into_iter().filter(|t| t.status != "completed") {
        let prio_boost = if task.priority == "high" { 0 } else if task.priority == "normal" { 10 } else { 20 };
        match task.due_at.as_deref().and_then(parse_local_datetime) {
            Some((due_date, Some(due_dt))) => {
                let mins = (due_dt - local_naive).num_minutes();
                if mins < 0 {
                    overdue_tasks.push(TaskTiming {
                        task,
                        minutes_remaining: Some(mins),
                        due_label: format_remaining_duration(mins),
                        urgency_rank: prio_boost,
                    });
                } else if due_date == today {
                    due_today_tasks.push(TaskTiming {
                        task,
                        minutes_remaining: Some(mins),
                        due_label: format!(
                            "due today at {} ({})",
                            due_dt.format("%I:%M %p").to_string().trim_start_matches('0'),
                            format_remaining_duration(mins)
                        ),
                        urgency_rank: 100 + prio_boost + (mins.min(1440) / 30) as i32,
                    });
                } else if due_date <= today + Duration::days(7) {
                    let days = (due_date - today).num_days();
                    upcoming_tasks.push(TaskTiming {
                        task,
                        minutes_remaining: Some(mins),
                        due_label: format!("due in {}d ({})", days, due_date.format("%b %d")),
                        urgency_rank: 200 + prio_boost + (days as i32 * 5),
                    });
                } else {
                    other_pending_tasks.push(TaskTiming {
                        task,
                        minutes_remaining: Some(mins),
                        due_label: due_date.format("%b %d").to_string(),
                        urgency_rank: 300 + prio_boost,
                    });
                }
            }
            Some((due_date, None)) => {
                if due_date < today {
                    let days_over = (today - due_date).num_days();
                    overdue_tasks.push(TaskTiming {
                        task,
                        minutes_remaining: Some(-days_over * 1440),
                        due_label: format!("{}d overdue ({})", days_over, due_date.format("%b %d")),
                        urgency_rank: prio_boost,
                    });
                } else if due_date == today {
                    let eod = today.and_hms_opt(23, 59, 0).unwrap_or(local_naive);
                    let mins = (eod - local_naive).num_minutes().max(1);
                    due_today_tasks.push(TaskTiming {
                        task,
                        minutes_remaining: Some(mins),
                        due_label: format!("due today (~{}h left today)", (mins / 60).max(1)),
                        urgency_rank: 120 + prio_boost,
                    });
                } else if due_date <= today + Duration::days(7) {
                    let days = (due_date - today).num_days();
                    upcoming_tasks.push(TaskTiming {
                        task,
                        minutes_remaining: Some(days * 1440),
                        due_label: format!("due in {}d ({})", days, due_date.format("%b %d")),
                        urgency_rank: 200 + prio_boost + (days as i32 * 5),
                    });
                } else {
                    other_pending_tasks.push(TaskTiming {
                        task,
                        minutes_remaining: None,
                        due_label: due_date.format("%b %d").to_string(),
                        urgency_rank: 300 + prio_boost,
                    });
                }
            }
            None => {
                other_pending_tasks.push(TaskTiming {
                    task,
                    minutes_remaining: None,
                    due_label: "no due date".to_string(),
                    urgency_rank: 400 + prio_boost,
                });
            }
        }
    }

    overdue_tasks.sort_by_key(|t| t.urgency_rank);
    due_today_tasks.sort_by_key(|t| t.urgency_rank);
    upcoming_tasks.sort_by_key(|t| t.urgency_rank);
    other_pending_tasks.sort_by_key(|t| t.urgency_rank);

    let mut project_digests = Vec::new();
    for proj in all_projects
        .into_iter()
        .filter(|p| !p.archived && p.status != "Completed")
        .take(6)
    {
        let p_milestones: Vec<ProjectMilestone> = all_milestones
            .iter()
            .filter(|m| m.project_id == proj.id)
            .cloned()
            .collect();
        let completed_milestones_count = p_milestones.iter().filter(|m| m.completed).count();
        let pending_milestones: Vec<ProjectMilestone> =
            p_milestones.into_iter().filter(|m| !m.completed).collect();

        let linked_pending_tasks: Vec<Task> = overdue_tasks
            .iter()
            .chain(due_today_tasks.iter())
            .chain(upcoming_tasks.iter())
            .chain(other_pending_tasks.iter())
            .filter(|t| t.task.project_id.as_deref() == Some(&proj.id))
            .map(|t| t.task.clone())
            .take(5)
            .collect();

        let linked_notes_count = all_notes
            .iter()
            .filter(|n| n.project_id.as_deref() == Some(&proj.id))
            .count();

        let has_description = !proj.description.trim().is_empty();
        project_digests.push(ProjectDigest {
            project: proj,
            has_description,
            pending_milestones,
            completed_milestones_count,
            linked_pending_tasks,
            linked_notes_count,
        });
    }

    let has_calendar_data = !all_events.is_empty();
    let tomorrow = today + Duration::days(1);
    let tomorrow_date = tomorrow.format("%Y-%m-%d").to_string();

    let mut today_events: Vec<CalendarEvent> = Vec::new();
    let mut tomorrow_events: Vec<CalendarEvent> = Vec::new();
    for ev in all_events {
        if let Some((d, _)) = parse_local_datetime(&ev.start_at) {
            if d == today {
                today_events.push(ev);
            } else if d == tomorrow {
                tomorrow_events.push(ev);
            }
        }
    }
    today_events.sort_by(|a, b| a.start_at.cmp(&b.start_at));
    tomorrow_events.sort_by(|a, b| a.start_at.cmp(&b.start_at));

    let due_tomorrow_tasks: Vec<TaskTiming> = upcoming_tasks
        .iter()
        .filter(|t| {
            t.task
                .due_at
                .as_deref()
                .and_then(parse_local_datetime)
                .map(|(d, _)| d == tomorrow)
                .unwrap_or(false)
        })
        .cloned()
        .collect();

    let mut next_event: Option<(CalendarEvent, Option<i64>)> = None;
    for ev in &today_events {
        if let Some((_, Some(ev_dt))) = parse_local_datetime(&ev.start_at) {
            let mins = (ev_dt - local_naive).num_minutes();
            if mins >= -15 {
                next_event = Some((ev.clone(), Some(mins)));
                break;
            }
        } else {
            next_event = Some((ev.clone(), None));
            break;
        }
    }

    let calendar_sync_connected: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_cursors WHERE provider = 'google_calendar' AND selected_container_id IS NOT NULL)",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);
    let tasks_sync_connected: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_cursors WHERE provider = 'google_tasks' AND selected_container_id IS NOT NULL)",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);

    let recent_notes: Vec<Note> = all_notes.into_iter().take(4).collect();

    // Grab last few user/assistant lines from latest conversation so NEXUS avoids repeating answered questions
    let mut recent_chat_lines = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT role, content FROM ai_messages
         ORDER BY created_at DESC LIMIT 6",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
            for row in rows.flatten() {
                let clip: String = row.1.chars().take(120).collect();
                recent_chat_lines.push(format!("{}: {}", row.0, clip.replace('\n', " ")));
            }
        }
    }
    recent_chat_lines.reverse();
    let recent_chat_snippet = recent_chat_lines.join("\n");

    // Fingerprint of workspace state + local date + greeting period
    let mut hasher = Sha256::new();
    hasher.update(b"v2-smart-tod");
    hasher.update(local_date.as_bytes());
    hasher.update(greeting_period.as_bytes());
    hasher.update(preferred_language.as_bytes());
    hasher.update(user_name.as_bytes());
    for t in overdue_tasks
        .iter()
        .chain(due_today_tasks.iter())
        .chain(upcoming_tasks.iter())
        .chain(other_pending_tasks.iter())
        .take(25)
    {
        hasher.update(t.task.id.as_bytes());
        hasher.update(t.task.updated_at.as_bytes());
    }
    for p in &project_digests {
        hasher.update(p.project.id.as_bytes());
        hasher.update(p.project.updated_at.as_bytes());
        hasher.update(p.project.progress.to_string().as_bytes());
    }
    for e in today_events.iter().chain(tomorrow_events.iter()) {
        hasher.update(e.id.as_bytes());
        hasher.update(e.updated_at.as_bytes());
    }
    for n in &recent_notes {
        hasher.update(n.id.as_bytes());
        hasher.update(n.updated_at.as_bytes());
    }
    let fingerprint = format!("{:x}", hasher.finalize());

    Ok(BriefingAnalysis {
        now,
        local_date,
        tomorrow_date,
        greeting_period: greeting_period.to_string(),
        greeting_label: greeting_label.to_string(),
        user_name,
        preferred_language,
        overdue_tasks,
        due_today_tasks,
        due_tomorrow_tasks,
        upcoming_tasks,
        other_pending_tasks,
        projects: project_digests,
        today_events,
        tomorrow_events,
        next_event,
        has_calendar_data,
        calendar_sync_connected,
        tasks_sync_connected,
        recent_notes,
        profile_block,
        recent_chat_snippet,
        fingerprint,
    })
}

pub fn format_prompt_context(a: &BriefingAnalysis) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "Current Local Time: {} ({}, {})",
        a.now.format("%Y-%m-%d %I:%M %p"),
        a.greeting_label,
        a.now.format("%A")
    ));
    lines.push(format!("User Name: {}", a.user_name));
    lines.push(format!("Preferred Language: {}", a.preferred_language));
    lines.push(format!(
        "Google Sync: Calendar={}, Tasks={}",
        if a.calendar_sync_connected { "connected" } else { "not configured" },
        if a.tasks_sync_connected { "connected" } else { "not configured" }
    ));

    if let Some(ref pblock) = a.profile_block {
        lines.push(pblock.clone());
    }

    lines.push("\n[OVERDUE TASKS]".to_string());
    if a.overdue_tasks.is_empty() {
        lines.push("- None".to_string());
    } else {
        for t in a.overdue_tasks.iter().take(6) {
            lines.push(format!(
                "- {} [priority={}, {}, project={}]",
                t.task.title,
                t.task.priority,
                t.due_label,
                t.task.project_name.as_deref().unwrap_or("none")
            ));
        }
    }

    lines.push("\n[TASKS DUE TODAY]".to_string());
    if a.due_today_tasks.is_empty() {
        lines.push("- None".to_string());
    } else {
        for t in a.due_today_tasks.iter().take(6) {
            lines.push(format!(
                "- {} [priority={}, {}, project={}]",
                t.task.title,
                t.task.priority,
                t.due_label,
                t.task.project_name.as_deref().unwrap_or("none")
            ));
        }
    }

    lines.push("\n[UPCOMING DEADLINES (NEXT 1-7 DAYS)]".to_string());
    if a.upcoming_tasks.is_empty() {
        lines.push("- None".to_string());
    } else {
        for t in a.upcoming_tasks.iter().take(6) {
            lines.push(format!(
                "- {} [priority={}, {}, project={}]",
                t.task.title,
                t.task.priority,
                t.due_label,
                t.task.project_name.as_deref().unwrap_or("none")
            ));
        }
    }

    lines.push("\n[ACTIVE PROJECTS]".to_string());
    if a.projects.is_empty() {
        lines.push("- No active projects".to_string());
    } else {
        for p in &a.projects {
            let desc = if p.has_description {
                p.project.description.chars().take(140).collect::<String>()
            } else {
                "No description provided yet".to_string()
            };
            let unfinished_m: Vec<String> = p
                .pending_milestones
                .iter()
                .take(3)
                .map(|m| m.title.clone())
                .collect();
            lines.push(format!(
                "- {} (status={}, progress={}%, deadline={}, desc=\"{}\", unfinished_milestones={:?}, linked_pending_tasks={}, notes={})",
                p.project.name,
                p.project.status,
                p.project.progress,
                p.project.target_deadline.as_deref().unwrap_or("none"),
                desc,
                unfinished_m,
                p.linked_pending_tasks.len(),
                p.linked_notes_count
            ));
        }
    }

    lines.push("\n[TODAY'S CALENDAR EVENTS]".to_string());
    if a.today_events.is_empty() {
        lines.push(if a.calendar_sync_connected {
            "- No events scheduled today".to_string()
        } else {
            "- No calendar events available locally today".to_string()
        });
    } else {
        for ev in a.today_events.iter().take(8) {
            lines.push(format!(
                "- {} ({}{})",
                ev.title,
                ev.start_at,
                if ev.location.trim().is_empty() {
                    String::new()
                } else {
                    format!(", {}", ev.location)
                }
            ));
        }
    }

    lines.push(format!("\n[TOMORROW'S CALENDAR EVENTS ({})]", a.tomorrow_date));
    if a.tomorrow_events.is_empty() {
        lines.push("- No events scheduled tomorrow".to_string());
    } else {
        for ev in a.tomorrow_events.iter().take(8) {
            lines.push(format!(
                "- {} ({}{})",
                ev.title,
                ev.start_at,
                if ev.location.trim().is_empty() {
                    String::new()
                } else {
                    format!(", {}", ev.location)
                }
            ));
        }
    }

    lines.push(format!("\n[TASKS DUE TOMORROW ({})]", a.tomorrow_date));
    if a.due_tomorrow_tasks.is_empty() {
        lines.push("- None".to_string());
    } else {
        for t in a.due_tomorrow_tasks.iter().take(6) {
            lines.push(format!(
                "- {} [priority={}, {}, project={}]",
                t.task.title,
                t.task.priority,
                t.due_label,
                t.task.project_name.as_deref().unwrap_or("none")
            ));
        }
    }

    if !a.recent_notes.is_empty() {
        lines.push("\n[RECENT NOTES]".to_string());
        for n in &a.recent_notes {
            let preview: String = n.content.chars().take(90).collect();
            lines.push(format!("- {}: {}", n.title, preview.replace('\n', " ")));
        }
    }

    if !a.recent_chat_snippet.is_empty() {
        lines.push("\n[RECENT CHAT (DO NOT REPEAT QUESTIONS ALREADY ANSWERED HERE)]".to_string());
        lines.push(a.recent_chat_snippet.clone());
    }

    lines.join("\n")
}

/// Ensures at most ONE question sentence (ending with `?`) appears in the briefing paragraphs.
pub fn enforce_max_one_question(paragraphs: &mut Vec<String>) {
    let mut question_seen = false;
    for p in paragraphs.iter_mut() {
        let mut kept = String::new();
        let mut start = 0usize;
        let bytes = p.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'?' || b == b'.' || b == b'!' {
                let sentence = p[start..=i].trim();
                if b == b'?' {
                    if !question_seen {
                        question_seen = true;
                        if !kept.is_empty() {
                            kept.push(' ');
                        }
                        kept.push_str(sentence);
                    }
                    // Skip subsequent questions
                } else {
                    if !kept.is_empty() {
                        kept.push(' ');
                    }
                    kept.push_str(sentence);
                }
                start = i + 1;
            }
            i += 1;
        }
        if start < bytes.len() {
            let tail = p[start..].trim();
            if !tail.is_empty() {
                if !kept.is_empty() {
                    kept.push(' ');
                }
                kept.push_str(tail);
            }
        }
        *p = kept.trim().to_string();
    }
    paragraphs.retain(|p| !p.is_empty());
}

fn sanitize_target_section(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "tasks" | "calendar" | "projects" | "notes" | "ai" => raw.trim().to_lowercase(),
        _ => "tasks".to_string(),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAiBriefingJson {
    paragraphs: Vec<String>,
    #[serde(default)]
    suggestions: Vec<RawAiSuggestion>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAiSuggestion {
    title: String,
    detail: String,
    action_label: Option<String>,
    target_section: Option<String>,
    priority: Option<String>,
}

pub fn is_placeholder_text(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return true;
    }
    let alnum_count = trimmed.chars().filter(|c| c.is_alphanumeric()).count();
    if alnum_count < 4 {
        return true;
    }
    let lower = trimmed.to_lowercase();
    matches!(
        lower.as_str(),
        "..." | ". . ." | "tbd" | "n/a" | "none" | "placeholder"
    )
}

pub fn parse_ai_briefing_json(
    raw: &str,
    analysis: &BriefingAnalysis,
) -> Result<DashboardBriefing, String> {
    let mut cleaned = raw.trim().to_string();
    if let Some(end_think) = cleaned.find("</think>") {
        cleaned = cleaned[end_think + 8..].trim().to_string();
    }
    if cleaned.starts_with("```") {
        cleaned = cleaned
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim()
            .to_string();
    }
    // Extract outer JSON object if wrapped in prose
    if let (Some(start), Some(end)) = (cleaned.find('{'), cleaned.rfind('}')) {
        if end > start {
            cleaned = cleaned[start..=end].to_string();
        }
    }

    let parsed: RawAiBriefingJson = serde_json::from_str(&cleaned)
        .map_err(|e| format!("Failed to parse AI briefing JSON: {e}"))?;

    let mut paragraphs: Vec<String> = parsed
        .paragraphs
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !is_placeholder_text(s))
        .take(4)
        .collect();

    if paragraphs.is_empty() {
        return Err("AI briefing returned empty or placeholder paragraphs.".to_string());
    }

    enforce_max_one_question(&mut paragraphs);
    if paragraphs.is_empty() {
        return Err("AI briefing paragraphs became empty after sanitization.".to_string());
    }

    let mut suggestions: Vec<BriefingSuggestion> = parsed
        .suggestions
        .into_iter()
        .enumerate()
        .filter(|(_, s)| !is_placeholder_text(&s.title) && !is_placeholder_text(&s.detail))
        .take(3)
        .map(|(idx, s)| BriefingSuggestion {
            id: format!("ai-sug-{}", idx + 1),
            title: s.title.trim().to_string(),
            detail: s.detail.trim().to_string(),
            action_label: s
                .action_label
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or("Open")
                .to_string(),
            target_section: sanitize_target_section(
                s.target_section.as_deref().unwrap_or("tasks"),
            ),
            priority: if s.priority.as_deref() == Some("high") {
                "high".to_string()
            } else {
                "normal".to_string()
            },
        })
        .collect();

    if suggestions.is_empty() {
        suggestions = build_deterministic_suggestions(analysis);
    }

    Ok(DashboardBriefing {
        paragraphs,
        suggestions,
        greeting_period: analysis.greeting_period.clone(),
        local_date: analysis.local_date.clone(),
        generated_at: chrono::Utc::now().to_rfc3339(),
        source: "ai".to_string(),
        fingerprint: analysis.fingerprint.clone(),
        error: None,
    })
}

pub fn build_deterministic_suggestions(a: &BriefingAnalysis) -> Vec<BriefingSuggestion> {
    let mut out: Vec<BriefingSuggestion> = Vec::new();
    let mut seen_titles = std::collections::HashSet::new();
    let mut push_unique = |item: BriefingSuggestion| {
        let key = item.title.trim().to_lowercase();
        if seen_titles.insert(key) {
            out.push(item);
        }
    };

    if a.greeting_period == "night" {
        // Good Night / Tomorrow Preparation Mode
        if let Some(ev) = a.tomorrow_events.first() {
            let time_str = parse_local_datetime(&ev.start_at)
                .and_then(|(_, dt)| dt)
                .map(|dt| dt.format("%I:%M %p").to_string().trim_start_matches('0').to_string())
                .unwrap_or_else(|| "tomorrow".to_string());
            push_unique(BriefingSuggestion {
                id: format!("sug-tmw-ev-{}", ev.id),
                title: format!("Prepare for {}", ev.title),
                detail: format!(
                    "Tomorrow at {}{}",
                    time_str,
                    if ev.location.trim().is_empty() {
                        String::new()
                    } else {
                        format!(" • {}", ev.location)
                    }
                ),
                action_label: "Open Calendar".to_string(),
                target_section: "calendar".to_string(),
                priority: "high".to_string(),
            });
        }
        if let Some(tmw_t) = a.due_tomorrow_tasks.first() {
            push_unique(BriefingSuggestion {
                id: format!("sug-tmw-task-{}", tmw_t.task.id),
                title: format!("Prep for tomorrow: {}", tmw_t.task.title),
                detail: tmw_t.due_label.clone(),
                action_label: "Open Tasks".to_string(),
                target_section: "tasks".to_string(),
                priority: "high".to_string(),
            });
        }
        if let Some(over) = a.overdue_tasks.first() {
            push_unique(BriefingSuggestion {
                id: format!("sug-over-{}", over.task.id),
                title: format!("Resolve overdue: {}", over.task.title),
                detail: format!("{} • {} priority", over.due_label, over.task.priority),
                action_label: "Open Tasks".to_string(),
                target_section: "tasks".to_string(),
                priority: "high".to_string(),
            });
        }
        if let Some(proj) = a.projects.first() {
            push_unique(BriefingSuggestion {
                id: format!("sug-proj-{}", proj.project.id),
                title: format!("Review {} milestones", proj.project.name),
                detail: format!("{}% complete", proj.project.progress),
                action_label: "Open Projects".to_string(),
                target_section: "projects".to_string(),
                priority: "normal".to_string(),
            });
        }
        return out.into_iter().take(3).collect();
    }

    if let Some(over) = a.overdue_tasks.first() {
        push_unique(BriefingSuggestion {
            id: format!("sug-over-{}", over.task.id),
            title: format!("Resolve overdue: {}", over.task.title),
            detail: format!("{} • {} priority", over.due_label, over.task.priority),
            action_label: "Open Tasks".to_string(),
            target_section: "tasks".to_string(),
            priority: "high".to_string(),
        });
    } else if let Some(today_t) = a.due_today_tasks.first() {
        push_unique(BriefingSuggestion {
            id: format!("sug-today-{}", today_t.task.id),
            title: format!("Prioritize {}", today_t.task.title),
            detail: format!(
                "{}{}",
                today_t.due_label,
                today_t
                    .task
                    .project_name
                    .as_ref()
                    .map(|p| format!(" • {}", p))
                    .unwrap_or_default()
            ),
            action_label: "Open Tasks".to_string(),
            target_section: "tasks".to_string(),
            priority: "high".to_string(),
        });
    } else if let Some(up) = a.upcoming_tasks.first() {
        push_unique(BriefingSuggestion {
            id: format!("sug-up-{}", up.task.id),
            title: format!("Get ahead on {}", up.task.title),
            detail: up.due_label.clone(),
            action_label: "Open Tasks".to_string(),
            target_section: "tasks".to_string(),
            priority: if up.task.priority == "high" { "high" } else { "normal" }.to_string(),
        });
    }

    if let Some((ev, mins)) = &a.next_event {
        let timing = mins
            .map(format_remaining_duration)
            .unwrap_or_else(|| "today".to_string());
        push_unique(BriefingSuggestion {
            id: format!("sug-ev-{}", ev.id),
            title: format!("Prepare for {}", ev.title),
            detail: format!(
                "Starts {}{}",
                timing,
                if ev.location.trim().is_empty() {
                    String::new()
                } else {
                    format!(" • {}", ev.location)
                }
            ),
            action_label: "View Calendar".to_string(),
            target_section: "calendar".to_string(),
            priority: if mins.map(|m| m <= 90).unwrap_or(false) {
                "high".to_string()
            } else {
                "normal".to_string()
            },
        });
    } else if !a.due_today_tasks.is_empty() {
        push_unique(BriefingSuggestion {
            id: "sug-focus-block".to_string(),
            title: "Schedule a focused work block".to_string(),
            detail: "Your calendar has open space today for deep work".to_string(),
            action_label: "View Calendar".to_string(),
            target_section: "calendar".to_string(),
            priority: "normal".to_string(),
        });
    }

    if let Some(proj) = a.projects.first() {
        if !proj.has_description {
            push_unique(BriefingSuggestion {
                id: format!("sug-proj-desc-{}", proj.project.id),
                title: format!("Add details to {}", proj.project.name),
                detail: "Project description is currently missing".to_string(),
                action_label: "Open Projects".to_string(),
                target_section: "projects".to_string(),
                priority: "normal".to_string(),
            });
        } else if let Some(m) = proj.pending_milestones.first() {
            push_unique(BriefingSuggestion {
                id: format!("sug-proj-ms-{}", m.id),
                title: format!("Review milestone: {}", m.title),
                detail: format!("{} • {}% complete", proj.project.name, proj.project.progress),
                action_label: "Open Projects".to_string(),
                target_section: "projects".to_string(),
                priority: "normal".to_string(),
            });
        }
    }

    out.into_iter().take(3).collect()
}

pub fn build_deterministic_fallback(
    a: &BriefingAnalysis,
    error: Option<String>,
) -> DashboardBriefing {
    let mut paragraphs = Vec::new();
    let is_hinglish = a.preferred_language.eq_ignore_ascii_case("hinglish");

    if a.greeting_period == "night" {
        if a.tomorrow_events.is_empty() && a.due_tomorrow_tasks.is_empty() && a.overdue_tasks.is_empty() {
            paragraphs.push(format!(
                "Good Night, {}! Kal ({}) ke liye abhi koi scheduled event ya deadline pending nahi hai, isliye subah ka schedule bilkul open hai.",
                a.user_name, a.tomorrow_date
            ));
            paragraphs.push(
                "Aaj raat aaram se rest karo, aur agar kal ke liye kuch plan karna ho toh subah fresh start le sakte ho.".to_string(),
            );
        } else {
            let mut p1 = format!("Good Night, {}! Kal ke liye yeh main commitments hain:", a.user_name);
            if let Some(ev) = a.tomorrow_events.first() {
                let time_str = parse_local_datetime(&ev.start_at)
                    .and_then(|(_, dt)| dt)
                    .map(|dt| dt.format("%I:%M %p").to_string().trim_start_matches('0').to_string())
                    .unwrap_or_else(|| "scheduled".to_string());
                p1 = format!(
                    "Good Night, {}! Kal {} ko \"{}\" scheduled hai{}.",
                    a.user_name,
                    time_str,
                    ev.title,
                    if ev.location.trim().is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", ev.location)
                    }
                );
            }
            if let Some(tmw_t) = a.due_tomorrow_tasks.first() {
                p1.push(' ');
                p1.push_str(&format!(
                    "Saath hi \"{}\" kal ke liye due hai, isliye uski preparation aaj raat hi ready rakhna helpful rahega.",
                    tmw_t.task.title
                ));
            }
            paragraphs.push(p1);

            if let Some(over) = a.overdue_tasks.first() {
                paragraphs.push(format!(
                    "Overdue backlog mein \"{}\" ({}) abhi pending hai — kal subah sabse pehle isko clear karna best rahega taaki baaki kaam smoothly chale.",
                    over.task.title, over.due_label
                ));
            } else if let Some(proj) = a.projects.first() {
                paragraphs.push(format!(
                    "Project side pe \"{}\" ({}% complete) active hai; kal ke liye agla chhota step decide karke rakhoge toh din smooth start hoga.",
                    proj.project.name, proj.project.progress
                ));
            }
        }

        enforce_max_one_question(&mut paragraphs);
        return DashboardBriefing {
            paragraphs,
            suggestions: build_deterministic_suggestions(a),
            greeting_period: a.greeting_period.clone(),
            local_date: a.local_date.clone(),
            generated_at: chrono::Utc::now().to_rfc3339(),
            source: "fallback".to_string(),
            fingerprint: a.fingerprint.clone(),
            error,
        };
    }

    // Paragraph 1: Priorities & deadlines with real time reasoning
    if let Some(top_today) = a.due_today_tasks.first() {
        let mut p1 = if is_hinglish {
            format!(
                "{}, {}! Aaj sabse important priority \"{}\" hai ({}).",
                a.greeting_label, a.user_name, top_today.task.title, top_today.due_label
            )
        } else {
            format!(
                "{}, {}! Your top priority right now is \"{}\" ({}).",
                a.greeting_label, a.user_name, top_today.task.title, top_today.due_label
            )
        };
        if !a.overdue_tasks.is_empty() {
            let over = &a.overdue_tasks[0];
            p1.push(' ');
            p1.push_str(&format!(
                "You also have \"{}\" ({}) that needs a quick catch-up so it doesn't slip further.",
                over.task.title, over.due_label
            ));
        }
        paragraphs.push(p1);
    } else if let Some(over) = a.overdue_tasks.first() {
        paragraphs.push(format!(
            "{}, {}! \"{}\" is currently {} — tackling it first will clear your backlog before anything else stacks up.",
            a.greeting_label, a.user_name, over.task.title, over.due_label
        ));
    } else if let Some(up) = a.upcoming_tasks.first() {
        paragraphs.push(format!(
            "{}, {}! Nothing is due today, which gives you breathing room to get ahead on \"{}\" ({}).",
            a.greeting_label, a.user_name, up.task.title, up.due_label
        ));
    } else {
        paragraphs.push(format!(
            "{}, {}! Your deadline queue is clear right now, so this is a great window for deep work or planning ahead.",
            a.greeting_label, a.user_name
        ));
    }

    // Paragraph 2: Calendar + Project understanding + at most ONE grounded question if a gap exists
    let mut p2_parts = Vec::new();
    if let Some((ev, mins)) = &a.next_event {
        let timing = mins
            .map(format_remaining_duration)
            .unwrap_or_else(|| "today".to_string());
        p2_parts.push(format!(
            "On your calendar, \"{}\" starts {}{}.",
            ev.title,
            timing,
            if ev.location.trim().is_empty() {
                String::new()
            } else {
                format!(" at {}", ev.location)
            }
        ));
    } else if !a.has_calendar_data && !a.calendar_sync_connected {
        p2_parts.push(
            "No calendar events are available locally today, leaving your schedule open unless you have external commitments."
                .to_string(),
        );
    } else {
        p2_parts.push(
            "Your calendar is clear for the rest of today, giving you an uninterrupted focus window."
                .to_string(),
        );
    }

    if let Some(proj) = a.projects.first() {
        if !proj.has_description {
            p2_parts.push(format!(
                "Your project \"{}\" is at {}% progress, though its description and details aren't saved yet — what's the next concrete piece you're working on for it?",
                proj.project.name, proj.project.progress
            ));
        } else if !proj.pending_milestones.is_empty() {
            let ms = &proj.pending_milestones[0];
            p2_parts.push(format!(
                "\"{}\" is at {}% with {} unfinished milestone(s) (next: \"{}\"). Are you tackling that yourself or waiting on someone else?",
                proj.project.name,
                proj.project.progress,
                proj.pending_milestones.len(),
                ms.title
            ));
        } else {
            p2_parts.push(format!(
                "Your active project \"{}\" is at {}% progress.",
                proj.project.name, proj.project.progress
            ));
        }
    }

    paragraphs.push(p2_parts.join(" "));
    enforce_max_one_question(&mut paragraphs);

    DashboardBriefing {
        paragraphs,
        suggestions: build_deterministic_suggestions(a),
        greeting_period: a.greeting_period.clone(),
        local_date: a.local_date.clone(),
        generated_at: chrono::Utc::now().to_rfc3339(),
        source: "fallback".to_string(),
        fingerprint: a.fingerprint.clone(),
        error,
    }
}

pub fn load_cached_briefing(conn: &Connection) -> Option<DashboardBriefing> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT briefing_json FROM ai_briefing_cache WHERE id = 'latest' LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();
    raw.and_then(|s| serde_json::from_str::<DashboardBriefing>(&s).ok())
        .filter(|b| {
            !b.paragraphs.is_empty()
                && b.paragraphs.iter().all(|p| !is_placeholder_text(p))
        })
}

pub fn save_cached_briefing(
    conn: &Connection,
    briefing: &DashboardBriefing,
) -> Result<(), String> {
    let json = serde_json::to_string(briefing).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO ai_briefing_cache (id, fingerprint, local_date, greeting_period, briefing_json, generated_at)
         VALUES ('latest', ?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET
            fingerprint = excluded.fingerprint,
            local_date = excluded.local_date,
            greeting_period = excluded.greeting_period,
            briefing_json = excluded.briefing_json,
            generated_at = excluded.generated_at",
        params![
            briefing.fingerprint,
            briefing.local_date,
            briefing.greeting_period,
            json,
            briefing.generated_at
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn build_briefing_messages(analysis: &BriefingAnalysis) -> Vec<crate::ai::gemini::ChatMessage> {
    let is_night = analysis.greeting_period == "night";
    let mode_rule = if is_night {
        "GOOD NIGHT / TOMORROW PREPARATION MODE: Write 2 to 4 natural, conversational paragraphs in Hinglish (warm, practical, never robotic). Focus on TOMORROW'S events, TOMORROW'S deadlines, any overdue tasks that still need attention, and what deserves preparation tonight."
    } else {
        "Write 2 to 3 short, conversational paragraphs matching Preferred Language (English, or natural Hinglish if Hinglish)."
    };

    let system_prompt = format!(
        "\
You are NEXUS, a proactive, intelligent personal AI assistant generating the user's dashboard briefing.
CRITICAL RULES:
1. Return ONLY valid JSON with real content (NEVER output placeholder dots like '...' or '. . .'):
   {{\"paragraphs\": [\"<paragraph 1>\", \"<paragraph 2>\"], \"suggestions\": [{{\"title\": \"<short action title>\", \"detail\": \"<concise reason>\", \"actionLabel\": \"Open Tasks\", \"targetSection\": \"tasks\", \"priority\": \"high\"}}]}}
2. targetSection MUST be one of: \"tasks\", \"calendar\", \"projects\", \"notes\", \"ai\".
3. {mode_rule}
4. Reason about urgency, remaining hours/minutes before deadlines, competing tasks, project milestones, and calendar gaps/conflicts.
5. Never invent or fabricate project descriptions, task progress, locations, or unavailable data. If a project says 'No description provided yet', state clearly that its details aren't available yet.
6. Curiosity: Ask AT MOST ONE specific, high-value question ONLY if there is an actual gap in project/task info (and it wasn't already answered in Recent Chat). Otherwise ask zero questions.
7. Read-only: Never claim you created, modified, or rescheduled anything.
8. Output ONLY the JSON object, with no markdown fences, no <think> tags, and no extra text."
    );

    let user_prompt = format!(
        "/no_think\nGenerate a proactive NEXUS Briefing and 2-3 grounded suggestions from this verified local workspace snapshot:\n\n{}",
        format_prompt_context(analysis)
    );

    vec![
        crate::ai::gemini::ChatMessage {
            role: "system".to_string(),
            content: system_prompt.to_string(),
            tool_calls: None,
            tool_name: None,
        },
        crate::ai::gemini::ChatMessage {
            role: "user".to_string(),
            content: user_prompt,
            tool_calls: None,
            tool_name: None,
        },
    ]
}

pub async fn generate_or_get_briefing(
    api_key: Option<&str>,
    model: &str,
    analysis: BriefingAnalysis,
    cached: Option<DashboardBriefing>,
    force_refresh: bool,
) -> DashboardBriefing {
    if !force_refresh {
        if let Some(ref c) = cached {
            if c.fingerprint == analysis.fingerprint
                && c.local_date == analysis.local_date
                && c.greeting_period == analysis.greeting_period
                && c.source == "ai"
            {
                let mut hit = c.clone();
                hit.source = "cache".to_string();
                return hit;
            }
        }
    }

    let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) else {
        return fallback_with_cache(
            cached,
            &analysis,
            Some("Google AI Studio API key is not configured.".to_string()),
        );
    };

    let client = match crate::ai::gemini::GeminiClient::new(key) {
        Ok(c) => c,
        Err(e) => {
            return fallback_with_cache(cached, &analysis, Some(e));
        }
    };

    let messages = build_briefing_messages(&analysis);
    let (_tx, mut cancel_rx) = tokio::sync::watch::channel(false);
    let cfg = crate::ai::gemini::GenerationConfig {
        num_ctx: 32768,
        num_predict: 1024,
        think: Some(false),
        temperature: 0.5,
        timeout_secs: 25,
    };

    let fut = client.chat_with_tools_stream_configured_detailed(
        model,
        &messages,
        None::<&[Value]>,
        cfg,
        &mut cancel_rx,
        |_| {},
    );
    match tokio::time::timeout(std::time::Duration::from_secs(25), fut).await {
        Ok(Ok(turn)) => {
            if turn.content.trim().is_empty() {
                return fallback_with_cache(
                    cached,
                    &analysis,
                    Some("Gemini returned an empty briefing response.".to_string()),
                );
            }
            match parse_ai_briefing_json(&turn.content, &analysis) {
                Ok(briefing) => briefing,
                Err(err) => fallback_with_cache(cached, &analysis, Some(err)),
            }
        }
        Ok(Err(err)) => fallback_with_cache(cached, &analysis, Some(err.message)),
        Err(_) => fallback_with_cache(
            cached,
            &analysis,
            Some("Briefing generation timed out after 25s.".to_string()),
        ),
    }
}

fn fallback_with_cache(
    cached: Option<DashboardBriefing>,
    analysis: &BriefingAnalysis,
    err: Option<String>,
) -> DashboardBriefing {
    if let Some(mut c) = cached {
        if c.local_date == analysis.local_date {
            c.source = "cache".to_string();
            c.error = err;
            return c;
        }
    }
    build_deterministic_fallback(analysis, err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::models::{CreateEventInput, CreateMilestoneInput, CreateProjectInput, CreateTaskInput};
    use chrono::TimeZone;

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        db::run_migrations(&conn).unwrap();
        conn
    }

    #[test]
    fn greeting_boundaries_cover_morning_afternoon_evening_night() {
        assert_eq!(greeting_for_hour(3), ("night", "Good Night"));
        assert_eq!(greeting_for_hour(4), ("morning", "Good Morning"));
        assert_eq!(greeting_for_hour(8), ("morning", "Good Morning"));
        assert_eq!(greeting_for_hour(11), ("morning", "Good Morning"));
        assert_eq!(greeting_for_hour(12), ("afternoon", "Good Afternoon"));
        assert_eq!(greeting_for_hour(13), ("afternoon", "Good Afternoon"));
        assert_eq!(greeting_for_hour(16), ("afternoon", "Good Afternoon"));
        assert_eq!(greeting_for_hour(17), ("evening", "Good Evening"));
        assert_eq!(greeting_for_hour(18), ("evening", "Good Evening"));
        assert_eq!(greeting_for_hour(20), ("evening", "Good Evening"));
        assert_eq!(greeting_for_hour(21), ("night", "Good Night"));
        assert_eq!(greeting_for_hour(22), ("night", "Good Night"));
        assert_eq!(greeting_for_hour(0), ("night", "Good Night"));

        // Verify full briefing analysis switches from night (03:30) to morning (04:00 & 04:24) on the same date
        let conn = setup_db();
        let at_0330 = Local.with_ymd_and_hms(2026, 12, 19, 3, 30, 0).unwrap();
        let at_0400 = Local.with_ymd_and_hms(2026, 12, 19, 4, 0, 0).unwrap();
        let at_0424 = Local.with_ymd_and_hms(2026, 12, 19, 4, 24, 0).unwrap();
        assert_eq!(build_briefing_analysis(&conn, at_0330).unwrap().greeting_period, "night");
        let a_0400 = build_briefing_analysis(&conn, at_0400).unwrap();
        assert_eq!(a_0400.greeting_period, "morning");
        assert_eq!(a_0400.local_date, "2026-12-19");
        let a_0424 = build_briefing_analysis(&conn, at_0424).unwrap();
        assert_eq!(a_0424.greeting_period, "morning");
        assert_eq!(a_0424.local_date, "2026-12-19");
    }

    #[test]
    fn analyzes_due_today_overdue_competing_deadlines_and_missing_project_desc() {
        let conn = setup_db();
        let now = Local.with_ymd_and_hms(2026, 12, 16, 13, 45, 0).unwrap();

        let proj = repository::create_project(
            &conn,
            CreateProjectInput {
                name: "CST 1410 Group Project".into(),
                description: Some("".into()), // missing description
                phase: Some("Execution".into()),
                status: Some("Active".into()),
                priority: Some("high".into()),
                start_date: None,
                target_deadline: Some("2026-12-16".into()),
                color: None,
            },
        )
        .unwrap();

        repository::create_milestone(
            &conn,
            CreateMilestoneInput {
                project_id: proj.id.clone(),
                title: "Slides & Demo".into(),
                due_at: Some("2026-12-16".into()),
                sort_order: Some(0),
            },
        )
        .unwrap();

        repository::create_task(
            &conn,
            CreateTaskInput {
                project_id: Some(proj.id.clone()),
                title: "Submit CST 1410 Report".into(),
                description: None,
                category: Some("University".into()),
                priority: Some("high".into()),
                due_at: Some("2026-12-16T23:00:00".into()),
            },
        )
        .unwrap();

        repository::create_task(
            &conn,
            CreateTaskInput {
                project_id: None,
                title: "Overdue Invoice".into(),
                description: None,
                category: Some("Business".into()),
                priority: Some("high".into()),
                due_at: Some("2026-12-15T18:00:00".into()),
            },
        )
        .unwrap();

        let analysis = build_briefing_analysis(&conn, now).unwrap();
        assert_eq!(analysis.greeting_period, "afternoon");
        assert_eq!(analysis.overdue_tasks.len(), 1);
        assert_eq!(analysis.due_today_tasks.len(), 1);
        assert!(analysis.due_today_tasks[0].due_label.contains("9h 15m"));
        assert!(!analysis.projects[0].has_description);
        assert!(!analysis.has_calendar_data);

        let fallback = build_deterministic_fallback(&analysis, None);
        let joined = fallback.paragraphs.join(" ");
        assert!(joined.contains("Good Afternoon"));
        assert!(joined.contains("Submit CST 1410 Report"));
        assert!(joined.contains("aren't saved yet"));
        assert!(joined.matches('?').count() <= 1);
    }

    #[test]
    fn enforces_maximum_one_question_and_parses_ai_json() {
        let conn = setup_db();
        let now = Local.with_ymd_and_hms(2026, 12, 16, 13, 45, 0).unwrap();
        let analysis = build_briefing_analysis(&conn, now).unwrap();

        let raw = r#"<think>internal</think>
```json
{
  "paragraphs": [
    "Good Afternoon! You have a clear afternoon ahead. Want to focus on deep work?",
    "Your project has no description yet. Can you add one? Should I remind you later?"
  ],
  "suggestions": [
    {
      "title": "Add project details",
      "detail": "Clarify goals",
      "actionLabel": "Open Projects",
      "targetSection": "projects",
      "priority": "normal"
    }
  ]
}
```"#;
        let parsed = parse_ai_briefing_json(raw, &analysis).unwrap();
        assert_eq!(parsed.source, "ai");
        assert_eq!(parsed.paragraphs.join(" ").matches('?').count(), 1);
        assert_eq!(parsed.suggestions[0].target_section, "projects");
    }

    #[tokio::test]
    async fn ollama_offline_and_cache_fallback_behave_gracefully() {
        let conn = setup_db();
        let now = Local.with_ymd_and_hms(2026, 12, 16, 14, 0, 0).unwrap();
        repository::create_event(
            &conn,
            CreateEventInput {
                title: "Design Sync".into(),
                description: None,
                start_at: "2026-12-16T15:30:00".into(),
                end_at: Some("2026-12-16T16:30:00".into()),
                location: Some("Zoom".into()),
                event_type: Some("meeting".into()),
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            },
        )
        .unwrap();

        let analysis = build_briefing_analysis(&conn, now).unwrap();

        // 1. Missing API key with no cache -> deterministic fallback
        let res = generate_or_get_briefing(
            None,
            "gemini-2.5-flash",
            analysis.clone(),
            None,
            true,
        )
        .await;
        assert_eq!(res.source, "fallback");
        assert!(res.error.is_some());
        assert!(res.paragraphs.join(" ").contains("Design Sync"));

        // 2. With cached briefing saved -> returns cached briefing cleanly
        let mut cached = res.clone();
        cached.source = "ai".to_string();
        cached.paragraphs = vec!["Cached AI briefing paragraph.".to_string()];
        save_cached_briefing(&conn, &cached).unwrap();
        let loaded = load_cached_briefing(&conn).unwrap();

        let res2 = generate_or_get_briefing(
            None,
            "gemini-2.5-flash",
            analysis,
            Some(loaded),
            true,
        )
        .await;
        assert_eq!(res2.source, "cache");
        assert_eq!(res2.paragraphs[0], "Cached AI briefing paragraph.");
    }

    #[test]
    fn good_night_mode_prioritizes_tomorrow_and_rejects_placeholders() {
        let conn = setup_db();
        let now_night = Local.with_ymd_and_hms(2026, 12, 17, 23, 50, 0).unwrap();

        // Empty tomorrow -> clean open-schedule Hinglish briefing
        let empty_analysis = build_briefing_analysis(&conn, now_night).unwrap();
        assert_eq!(empty_analysis.greeting_period, "night");
        assert_eq!(empty_analysis.tomorrow_date, "2026-12-18");
        let empty_fb = build_deterministic_fallback(&empty_analysis, None);
        assert!(empty_fb.paragraphs.join(" ").contains("Good Night"));

        // Add tomorrow's event, tomorrow's task, and overdue task
        repository::create_event(
            &conn,
            CreateEventInput {
                title: "Meeting with Nasif".into(),
                description: None,
                start_at: "2026-12-18T19:30:00".into(),
                end_at: Some("2026-12-18T20:30:00".into()),
                location: Some("Mall of Emirates".into()),
                event_type: Some("meeting".into()),
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            },
        )
        .unwrap();
        repository::create_task(
            &conn,
            CreateTaskInput {
                project_id: None,
                title: "Submit Personal Assignment".into(),
                description: None,
                category: Some("University".into()),
                priority: Some("normal".into()),
                due_at: Some("2026-12-18T07:00:00".into()),
            },
        )
        .unwrap();
        repository::create_task(
            &conn,
            CreateTaskInput {
                project_id: None,
                title: "Overdue Group Part".into(),
                description: None,
                category: Some("University".into()),
                priority: Some("high".into()),
                due_at: Some("2026-12-16T23:00:00".into()),
            },
        )
        .unwrap();

        let analysis = build_briefing_analysis(&conn, now_night).unwrap();
        assert_eq!(analysis.tomorrow_events.len(), 1);
        assert_eq!(analysis.due_tomorrow_tasks.len(), 1);
        assert_eq!(analysis.overdue_tasks.len(), 1);

        let fb = build_deterministic_fallback(&analysis, None);
        let text = fb.paragraphs.join(" ");
        assert!(text.contains("Meeting with Nasif"));
        assert!(text.contains("Mall of Emirates"));
        assert!(text.contains("Submit Personal Assignment"));
        assert!(!fb.suggestions.is_empty());
        assert!(fb.suggestions.iter().any(|s| s.title.contains("Meeting with Nasif")));

        // Placeholder "..." JSON must be rejected and never cached
        let placeholder_raw = r#"{"paragraphs":[". . .",". . ."],"suggestions":[{"title":"...","detail":"..."}]}"#;
        assert!(parse_ai_briefing_json(placeholder_raw, &analysis).is_err());

        let mut bad_cache = fb.clone();
        bad_cache.paragraphs = vec![". . .".to_string()];
        save_cached_briefing(&conn, &bad_cache).unwrap();
        assert!(load_cached_briefing(&conn).is_none());

        // Date rollover at local midnight changes local_date and fingerprint
        let after_midnight = Local.with_ymd_and_hms(2026, 12, 18, 0, 5, 0).unwrap();
        let rolled = build_briefing_analysis(&conn, after_midnight).unwrap();
        assert_eq!(rolled.local_date, "2026-12-18");
        assert_ne!(rolled.fingerprint, analysis.fingerprint);
    }
}
