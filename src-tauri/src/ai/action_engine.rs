use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use rusqlite::Connection;

use crate::ai::tools::ExecutedAiAction;
use crate::db::repository;
use crate::models::{AiMessage, CalendarEvent, CreateEventInput, CreateNoteInput, CreateTaskInput};

#[derive(Debug, Clone)]
pub struct ExtractedCalendarEvent {
    pub title: String,
    pub date: NaiveDate,
    pub start_time: NaiveTime,
    pub end_time: NaiveTime,
    pub duration_minutes: i64,
    pub location: String,
    pub description: String,
    pub referenced_event: Option<CalendarEvent>,
}

#[derive(Debug, Clone)]
pub enum CalendarExtractionResult {
    Ready(ExtractedCalendarEvent),
    NeedsClarification(String),
    NotCalendarCreate,
}

#[derive(Debug, Clone)]
pub struct DeterministicActionOutcome {
    pub reply: String,
    pub executed_actions: Vec<ExecutedAiAction>,
    pub needs_google_calendar_sync: bool,
    pub needs_google_tasks_sync: bool,
    pub clarification_only: bool,
    pub diagnostics_stage: &'static str,
}

pub fn try_execute_deterministic_action(
    conn: &Connection,
    message: &str,
    recent_history: &[AiMessage],
    conversation_id: &str,
    request_id: &str,
    operation_id: Option<&str>,
    google_cal_connected: bool,
    google_tasks_connected: bool,
) -> Result<Option<DeterministicActionOutcome>, String> {
    try_execute_deterministic_action_at(
        conn,
        message,
        recent_history,
        conversation_id,
        request_id,
        operation_id,
        google_cal_connected,
        google_tasks_connected,
        Local::now(),
    )
}

pub fn try_execute_deterministic_action_at(
    conn: &Connection,
    message: &str,
    recent_history: &[AiMessage],
    conversation_id: &str,
    request_id: &str,
    operation_id: Option<&str>,
    google_cal_connected: bool,
    google_tasks_connected: bool,
    now: DateTime<Local>,
) -> Result<Option<DeterministicActionOutcome>, String> {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    // 1. Check idempotency by explicit client operation_id first (guards retries/regenerations/double-clicks)
    if let Some(op_id) = operation_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(existing_op) = repository::get_ai_operation_by_key(conn, op_id)? {
            if existing_op.status == "verified_local" {
                if existing_op.entity_type == "event" {
                    if let Some(ref eid) = existing_op.entity_id {
                        if let Ok(ev) = repository::get_event(conn, eid) {
                            return Ok(Some(DeterministicActionOutcome {
                                reply: format_verified_event_reply(&ev, &existing_op.sync_status, true),
                                executed_actions: vec![ExecutedAiAction {
                                    action_type: "duplicate_prevented".into(),
                                    entity_type: "event".into(),
                                    entity_id: ev.id.clone(),
                                    title: ev.title.clone(),
                                    summary: existing_op.summary.clone(),
                                    undoable: false,
                                    sync_target: Some("google_calendar".into()),
                                    sync_status: Some(existing_op.sync_status.clone()),
                                }],
                                needs_google_calendar_sync: false,
                                needs_google_tasks_sync: false,
                                clarification_only: false,
                                diagnostics_stage: "idempotent_replay",
                            }));
                        }
                    }
                } else if existing_op.entity_type == "task" {
                    if let Some(ref tid) = existing_op.entity_id {
                        if let Ok(t) = repository::get_task(conn, tid) {
                            return Ok(Some(DeterministicActionOutcome {
                                reply: format!("Already saved: \"{}\" is in your NEXUS Tasks.", t.title),
                                executed_actions: vec![ExecutedAiAction {
                                    action_type: "duplicate_prevented".into(),
                                    entity_type: "task".into(),
                                    entity_id: t.id.clone(),
                                    title: t.title.clone(),
                                    summary: existing_op.summary.clone(),
                                    undoable: false,
                                    sync_target: Some("google_tasks".into()),
                                    sync_status: Some(existing_op.sync_status.clone()),
                                }],
                                needs_google_calendar_sync: false,
                                needs_google_tasks_sync: false,
                                clarification_only: false,
                                diagnostics_stage: "idempotent_replay",
                            }));
                        }
                    }
                }
            }
        }
    }

    // 1.5. Compound multi-action (e.g. "Kal mujhe Studio Dashboard ka UI finish karna hai, task mein daal do. Aur calendar mein bhi add kar do.")
    if let Some(compound_outcome) = try_execute_compound_task_and_calendar(
        conn,
        trimmed,
        conversation_id,
        request_id,
        operation_id,
        google_cal_connected,
        google_tasks_connected,
        now,
    )? {
        return Ok(Some(compound_outcome));
    }

    // 1.6. Duration / date-range events (e.g. "My winter vacation is from 18 December to 5 January.")
    if let Some(duration_outcome) = try_execute_duration_event(
        conn,
        trimmed,
        conversation_id,
        request_id,
        operation_id,
        google_cal_connected,
        now,
    )? {
        return Ok(Some(duration_outcome));
    }

    // 2. Deterministic Calendar Event Creation (including follow-up & Hinglish calendar add)
    let existing_events = repository::list_events(conn)?;
    let effective_cal_prompt = resolve_followup_calendar_prompt(trimmed, recent_history, now);
    let cal_input = effective_cal_prompt.as_deref().unwrap_or(trimmed);
    match extract_calendar_event_at(cal_input, &existing_events, now) {
        CalendarExtractionResult::Ready(extracted) => {
            let outcome = execute_verified_calendar_create(
                conn,
                &extracted,
                conversation_id,
                request_id,
                operation_id,
                google_cal_connected,
                now,
            )?;
            return Ok(Some(outcome));
        }
        CalendarExtractionResult::NeedsClarification(question) => {
            return Ok(Some(DeterministicActionOutcome {
                reply: question,
                executed_actions: Vec::new(),
                needs_google_calendar_sync: false,
                needs_google_tasks_sync: false,
                clarification_only: true,
                diagnostics_stage: "clarification_needed",
            }));
        }
        CalendarExtractionResult::NotCalendarCreate => {}
    }

    // 3. Deterministic Note Creation (e.g. "Save a note: ...", "Create a note: ...")
    if let Some((title, content)) = extract_note_create(trimmed) {
        let semantic_key = format!("create_note:{}", title.to_lowercase());
        if let Some(op) = repository::get_ai_operation_by_key(conn, &semantic_key)? {
            if op.status == "verified_local" {
                return Ok(Some(DeterministicActionOutcome {
                    reply: format!("Note \"{title}\" is already saved in NEXUS Notes."),
                    executed_actions: vec![ExecutedAiAction {
                        action_type: "duplicate_prevented".into(),
                        entity_type: "note".into(),
                        entity_id: op.entity_id.unwrap_or_default(),
                        title: title.clone(),
                        summary: op.summary,
                        undoable: false,
                        sync_target: None,
                        sync_status: None,
                    }],
                    needs_google_calendar_sync: false,
                    needs_google_tasks_sync: false,
                    clarification_only: false,
                    diagnostics_stage: "idempotent_replay",
                }));
            }
        }
        let created = repository::create_note(
            conn,
            CreateNoteInput {
                title: title.clone(),
                content: Some(content),
                folder: Some("General".into()),
                pinned: Some(false),
                project_id: None,
            },
        )?;
        let verified = repository::get_note(conn, &created.id)?;
        let summary = format!("Saved note '{}'", verified.title);
        let key_to_use = operation_id.unwrap_or(&semantic_key);
        let _ = repository::record_ai_operation(
            conn,
            key_to_use,
            Some(conversation_id),
            Some(request_id),
            "create_note",
            "note",
            Some(&verified.id),
            "verified_local",
            "local_only",
            &summary,
            None,
        );
        return Ok(Some(DeterministicActionOutcome {
            reply: format!("Done! Saved note \"{}\" in NEXUS Notes.", verified.title),
            executed_actions: vec![ExecutedAiAction {
                action_type: "create_note".into(),
                entity_type: "note".into(),
                entity_id: verified.id,
                title: verified.title.clone(),
                summary,
                undoable: true,
                sync_target: None,
                sync_status: None,
            }],
            needs_google_calendar_sync: false,
            needs_google_tasks_sync: false,
            clarification_only: false,
            diagnostics_stage: "deterministic_verified",
        }));
    }

    // 4. Deterministic Task Creation (e.g. "Add a task to buy milk tomorrow")
    if let Some((title, due_at)) = extract_simple_task_create(trimmed, now) {
        let semantic_key = format!(
            "create_task:{}:{}",
            title.to_lowercase(),
            due_at.as_deref().unwrap_or("none")
        );
        if let Some(op) = repository::get_ai_operation_by_key(conn, &semantic_key)? {
            if op.status == "verified_local" {
                return Ok(Some(DeterministicActionOutcome {
                    reply: format!("Task \"{title}\" is already saved in NEXUS Tasks."),
                    executed_actions: vec![ExecutedAiAction {
                        action_type: "duplicate_prevented".into(),
                        entity_type: "task".into(),
                        entity_id: op.entity_id.unwrap_or_default(),
                        title: title.clone(),
                        summary: op.summary,
                        undoable: false,
                        sync_target: Some("google_tasks".into()),
                        sync_status: Some(op.sync_status),
                    }],
                    needs_google_calendar_sync: false,
                    needs_google_tasks_sync: false,
                    clarification_only: false,
                    diagnostics_stage: "idempotent_replay",
                }));
            }
        }
        let created = repository::create_task(
            conn,
            CreateTaskInput {
                project_id: None,
                title: title.clone(),
                description: None,
                category: None,
                priority: Some("normal".into()),
                due_at: due_at.clone(),
            },
        )?;
        let verified = repository::get_task(conn, &created.id)?;
        let sync_status = if google_tasks_connected {
            "pending"
        } else {
            "local_only"
        };
        let summary = format!("Created task '{}'", verified.title);
        let key_to_use = operation_id.unwrap_or(&semantic_key);
        let _ = repository::record_ai_operation(
            conn,
            key_to_use,
            Some(conversation_id),
            Some(request_id),
            "create_task",
            "task",
            Some(&verified.id),
            "verified_local",
            sync_status,
            &summary,
            None,
        );
        let due_note = due_at
            .as_deref()
            .and_then(|d| d.get(..10))
            .map(|d| format!(" (due {d})"))
            .unwrap_or_default();
        let sync_note = if google_tasks_connected {
            " Google Tasks sync is pending."
        } else {
            ""
        };
        return Ok(Some(DeterministicActionOutcome {
            reply: format!(
                "Done! Added task \"{}\"{due_note} to your NEXUS Tasks.{sync_note}",
                verified.title
            ),
            executed_actions: vec![ExecutedAiAction {
                action_type: "create_task".into(),
                entity_type: "task".into(),
                entity_id: verified.id,
                title: verified.title.clone(),
                summary,
                undoable: true,
                sync_target: Some("google_tasks".into()),
                sync_status: Some(sync_status.into()),
            }],
            needs_google_calendar_sync: false,
            needs_google_tasks_sync: google_tasks_connected,
            clarification_only: false,
            diagnostics_stage: "deterministic_verified",
        }));
    }

    Ok(None)
}

fn try_execute_compound_task_and_calendar(
    conn: &Connection,
    trimmed: &str,
    conversation_id: &str,
    request_id: &str,
    operation_id: Option<&str>,
    google_cal_connected: bool,
    google_tasks_connected: bool,
    now: DateTime<Local>,
) -> Result<Option<DeterministicActionOutcome>, String> {
    let lower = trimmed.to_lowercase();
    let has_task_clause = [
        "task mein daal",
        "task me daal",
        "task mein add",
        "task me add",
        "task bana do",
        "add a task to",
        "create a task to",
    ]
    .iter()
    .any(|m| lower.contains(m));

    let has_cal_clause = [
        "aur calendar mein bhi",
        "aur calendar me bhi",
        "calendar mein bhi add",
        "calendar me bhi add",
        "calendar mein bhi daal",
        "calendar me bhi daal",
        "also add to calendar",
        "also add it to the calendar",
        "and add to calendar",
        "and add it to the calendar",
    ]
    .iter()
    .any(|m| lower.contains(m));

    if !(has_task_clause && has_cal_clause) {
        return Ok(None);
    }

    let Some((title, due_at)) = extract_simple_task_create(trimmed, now) else {
        return Ok(None);
    };

    // 1) Create & verify the Task (idempotently, keyed by title + date)
    let task_sem_key = format!(
        "create_task:{}:{}",
        title.to_lowercase(),
        due_at.as_deref().and_then(|d| d.get(..10)).unwrap_or("none")
    );
    let mut actions = Vec::new();
    let mut needs_tasks_sync = false;
    let task_reply = if let Some(existing_op) = repository::get_ai_operation_by_key(conn, &task_sem_key)? {
        if existing_op.status == "verified_local" {
            actions.push(ExecutedAiAction {
                action_type: "duplicate_prevented".into(),
                entity_type: "task".into(),
                entity_id: existing_op.entity_id.unwrap_or_default(),
                title: title.clone(),
                summary: existing_op.summary,
                undoable: false,
                sync_target: Some("google_tasks".into()),
                sync_status: Some(existing_op.sync_status),
            });
            format!("Task \"{title}\" is already saved in NEXUS Tasks.")
        } else {
            let created = repository::create_task(
                conn,
                CreateTaskInput {
                    project_id: None,
                    title: title.clone(),
                    description: None,
                    category: None,
                    priority: Some("normal".into()),
                    due_at: due_at.clone(),
                },
            )?;
            let verified = repository::get_task(conn, &created.id)?;
            let sync_status = if google_tasks_connected { "pending" } else { "local_only" };
            let summary = format!("Created task '{}'", verified.title);
            let _ = repository::record_ai_operation(
                conn,
                &task_sem_key,
                Some(conversation_id),
                Some(request_id),
                "create_task",
                "task",
                Some(&verified.id),
                "verified_local",
                sync_status,
                &summary,
                None,
            );
            needs_tasks_sync = google_tasks_connected;
            actions.push(ExecutedAiAction {
                action_type: "create_task".into(),
                entity_type: "task".into(),
                entity_id: verified.id,
                title: verified.title.clone(),
                summary,
                undoable: true,
                sync_target: Some("google_tasks".into()),
                sync_status: Some(sync_status.into()),
            });
            let due_note = due_at
                .as_deref()
                .and_then(|d| d.get(..10))
                .map(|d| format!(" (due {d})"))
                .unwrap_or_default();
            format!("Done! Added task \"{}\"{due_note} to your NEXUS Tasks.", verified.title)
        }
    } else {
        let created = repository::create_task(
            conn,
            CreateTaskInput {
                project_id: None,
                title: title.clone(),
                description: None,
                category: None,
                priority: Some("normal".into()),
                due_at: due_at.clone(),
            },
        )?;
        let verified = repository::get_task(conn, &created.id)?;
        let sync_status = if google_tasks_connected { "pending" } else { "local_only" };
        let summary = format!("Created task '{}'", verified.title);
        let _ = repository::record_ai_operation(
            conn,
            &task_sem_key,
            Some(conversation_id),
            Some(request_id),
            "create_task",
            "task",
            Some(&verified.id),
            "verified_local",
            sync_status,
            &summary,
            None,
        );
        needs_tasks_sync = google_tasks_connected;
        actions.push(ExecutedAiAction {
            action_type: "create_task".into(),
            entity_type: "task".into(),
            entity_id: verified.id,
            title: verified.title.clone(),
            summary,
            undoable: true,
            sync_target: Some("google_tasks".into()),
            sync_status: Some(sync_status.into()),
        });
        let due_note = due_at
            .as_deref()
            .and_then(|d| d.get(..10))
            .map(|d| format!(" (due {d})"))
            .unwrap_or_default();
        format!("Done! Added task \"{}\"{due_note} to your NEXUS Tasks.", verified.title)
    };

    // 2) Create & verify the Calendar Event if time is present; otherwise ask one concise clarification
    let cal_date_opt = due_at
        .as_deref()
        .and_then(|d| d.get(..10))
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .or_else(|| extract_date(&lower, now.date_naive()));
    let cal_time_opt = extract_start_time(&lower);

    if let (Some(date), Some(start_time)) = (cal_date_opt, cal_time_opt) {
        let duration_minutes = extract_duration_minutes(&lower).unwrap_or(60);
        let end_time = extract_explicit_end_time(&lower, start_time)
            .unwrap_or_else(|| start_time + Duration::minutes(duration_minutes));
        let location = extract_location(trimmed, &lower);
        let extracted = ExtractedCalendarEvent {
            title: title.clone(),
            date,
            start_time,
            end_time,
            duration_minutes,
            location,
            description: String::new(),
            referenced_event: None,
        };
        let cal_outcome = execute_verified_calendar_create(
            conn,
            &extracted,
            conversation_id,
            request_id,
            operation_id,
            google_cal_connected,
            now,
        )?;
        let needs_cal_sync = cal_outcome.needs_google_calendar_sync;
        actions.extend(cal_outcome.executed_actions);
        return Ok(Some(DeterministicActionOutcome {
            reply: format!("{task_reply}\n\n{}", cal_outcome.reply),
            executed_actions: actions,
            needs_google_calendar_sync: needs_cal_sync,
            needs_google_tasks_sync: needs_tasks_sync,
            clarification_only: false,
            diagnostics_stage: "compound_task_and_calendar_verified",
        }));
    }

    let date_label = cal_date_opt
        .map(|d| format!(" on {}", d.format("%b %d")))
        .unwrap_or_default();
    Ok(Some(DeterministicActionOutcome {
        reply: format!(
            "{task_reply}\n\nWhat time should I schedule \"{title}\"{date_label} on your calendar?"
        ),
        executed_actions: actions,
        needs_google_calendar_sync: false,
        needs_google_tasks_sync: needs_tasks_sync,
        clarification_only: false,
        diagnostics_stage: "compound_task_saved_cal_time_needed",
    }))
}

fn execute_verified_calendar_create(
    conn: &Connection,
    extracted: &ExtractedCalendarEvent,
    conversation_id: &str,
    request_id: &str,
    operation_id: Option<&str>,
    google_cal_connected: bool,
    now: DateTime<Local>,
) -> Result<DeterministicActionOutcome, String> {
    let start_naive = NaiveDateTime::new(extracted.date, extracted.start_time);
    let end_naive = NaiveDateTime::new(extracted.date, extracted.end_time);
    let offset = now.offset();
    let start_dt = start_naive
        .and_local_timezone(*offset)
        .single()
        .unwrap_or_else(|| now.into());
    let end_dt = end_naive
        .and_local_timezone(*offset)
        .single()
        .unwrap_or_else(|| start_dt + Duration::minutes(extracted.duration_minutes));

    let start_iso = start_dt.to_rfc3339();
    let end_iso = end_dt.to_rfc3339();

    let semantic_key = format!(
        "create_event:{}:{}",
        extracted.title.trim().to_lowercase(),
        start_naive.format("%Y-%m-%dT%H:%M")
    );

    // Prevent semantic duplicate even across edited prompts or separate retries
    if let Some(existing_op) = repository::get_ai_operation_by_key(conn, &semantic_key)? {
        if existing_op.status == "verified_local" {
            if let Some(ref eid) = existing_op.entity_id {
                if let Ok(ev) = repository::get_event(conn, eid) {
                    return Ok(DeterministicActionOutcome {
                        reply: format_verified_event_reply(&ev, &existing_op.sync_status, true),
                        executed_actions: vec![ExecutedAiAction {
                            action_type: "duplicate_prevented".into(),
                            entity_type: "event".into(),
                            entity_id: ev.id.clone(),
                            title: ev.title.clone(),
                            summary: existing_op.summary.clone(),
                            undoable: false,
                            sync_target: Some("google_calendar".into()),
                            sync_status: Some(existing_op.sync_status.clone()),
                        }],
                        needs_google_calendar_sync: false,
                        needs_google_tasks_sync: false,
                        clarification_only: false,
                        diagnostics_stage: "duplicate_prevented",
                    });
                }
            }
        }
    }

    // Check existing calendar_events table for an identical title + start time
    let existing_events = repository::list_events(conn)?;
    let target_prefix = start_naive.format("%Y-%m-%dT%H:%M").to_string();
    if let Some(dup) = existing_events.iter().find(|e| {
        e.title.trim().eq_ignore_ascii_case(extracted.title.trim())
            && e.start_at.starts_with(&target_prefix)
    }) {
        let sync_status = if google_cal_connected {
            "pending"
        } else {
            "local_only"
        };
        return Ok(DeterministicActionOutcome {
            reply: format_verified_event_reply(dup, sync_status, true),
            executed_actions: vec![ExecutedAiAction {
                action_type: "duplicate_prevented".into(),
                entity_type: "event".into(),
                entity_id: dup.id.clone(),
                title: dup.title.clone(),
                summary: format!("Event '{}' already exists at that time", dup.title),
                undoable: false,
                sync_target: Some("google_calendar".into()),
                sync_status: Some(sync_status.into()),
            }],
            needs_google_calendar_sync: false,
            needs_google_tasks_sync: false,
            clarification_only: false,
            diagnostics_stage: "duplicate_prevented",
        });
    }

    let created = repository::create_event(
        conn,
        CreateEventInput {
            title: extracted.title.clone(),
            description: if extracted.description.is_empty() {
                None
            } else {
                Some(extracted.description.clone())
            },
            start_at: start_iso.clone(),
            end_at: Some(end_iso.clone()),
            location: if extracted.location.is_empty() {
                None
            } else {
                Some(extracted.location.clone())
            },
            event_type: Some("meeting".into()),
            event_kind: Some("single".into()),
            availability: Some("busy".into()),
            all_day: Some(false),
            project_id: None,
        },
    )?;

    // Read-back verification from SQLite
    let verified = repository::get_event(conn, &created.id)
        .map_err(|e| format!("Event verification failed after save: {e}"))?;
    if verified.title != extracted.title.trim() || !verified.start_at.starts_with(&target_prefix) {
        return Err("Saved event verification mismatch in SQLite.".to_string());
    }

    let sync_status = if google_cal_connected {
        "pending"
    } else {
        "local_only"
    };
    let summary = format!(
        "Scheduled '{}' on {} ({}–{})",
        verified.title,
        extracted.date.format("%b %d, %Y"),
        extracted.start_time.format("%I:%M %p").to_string().trim_start_matches('0'),
        extracted.end_time.format("%I:%M %p").to_string().trim_start_matches('0'),
    );

    let _ = repository::record_ai_operation(
        conn,
        &semantic_key,
        Some(conversation_id),
        Some(request_id),
        "create_event",
        "event",
        Some(&verified.id),
        "verified_local",
        sync_status,
        &summary,
        None,
    );
    if let Some(op_id) = operation_id.map(str::trim).filter(|s| !s.is_empty()) {
        let _ = repository::record_ai_operation(
            conn,
            op_id,
            Some(conversation_id),
            Some(request_id),
            "create_event",
            "event",
            Some(&verified.id),
            "verified_local",
            sync_status,
            &summary,
            None,
        );
    }

    Ok(DeterministicActionOutcome {
        reply: format_verified_event_reply(&verified, sync_status, false),
        executed_actions: vec![ExecutedAiAction {
            action_type: "create_event".into(),
            entity_type: "event".into(),
            entity_id: verified.id,
            title: verified.title.clone(),
            summary,
            undoable: true,
            sync_target: Some("google_calendar".into()),
            sync_status: Some(sync_status.into()),
        }],
        needs_google_calendar_sync: google_cal_connected,
        needs_google_tasks_sync: false,
        clarification_only: false,
        diagnostics_stage: "deterministic_verified",
    })
}

fn format_verified_event_reply(ev: &CalendarEvent, sync_status: &str, already_existed: bool) -> String {
    let sync_part = match sync_status {
        "synced" => " Synced to Google Calendar.",
        "pending" => " Google Calendar sync is pending.",
        "failed" => " Saved locally, but Google Calendar sync failed.",
        _ => "",
    };
    if ev.event_kind == "duration" || ev.all_day {
        if let Ok(start_d) = NaiveDate::parse_from_str(ev.start_at.get(..10).unwrap_or(""), "%Y-%m-%d") {
            let (days, inclusive_end) = match ev
                .end_at
                .as_deref()
                .and_then(|s| s.get(..10))
                .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            {
                Some(excl_end) if excl_end > start_d => {
                    let d = (excl_end - start_d).num_days();
                    (d, excl_end - Duration::days(1))
                }
                _ => (1, start_d),
            };
            let avail_label = match ev.availability.as_str() {
                "free" => "Free",
                "out_of_office" => "Out of Office",
                _ => "Busy",
            };
            let range_str = if inclusive_end > start_d {
                format!(
                    "{} to {} ({days} days, inclusive)",
                    start_d.format("%b %d, %Y"),
                    inclusive_end.format("%b %d, %Y")
                )
            } else {
                format!("{} (all day)", start_d.format("%b %d, %Y"))
            };
            if already_existed {
                return format!(
                    "\"{}\" is already on your NEXUS Calendar for {range_str} [{avail_label}].",
                    ev.title
                );
            }
            return format!(
                "Added \"{}\" to your NEXUS Calendar from {range_str} [{avail_label}].{sync_part}",
                ev.title
            );
        }
    }

    let (date_lbl, start_lbl) = parse_iso_date_time(&ev.start_at);
    let end_lbl = ev
        .end_at
        .as_deref()
        .map(|s| parse_iso_date_time(s).1)
        .filter(|s| !s.is_empty());

    let time_range = match (start_lbl.is_empty(), end_lbl) {
        (false, Some(end)) => format!("{start_lbl}–{end}"),
        (false, None) => start_lbl,
        _ => "scheduled time".to_string(),
    };
    let loc_part = if ev.location.trim().is_empty() {
        String::new()
    } else {
        format!(" Location: {}.", ev.location.trim())
    };
    if already_existed {
        format!(
            "\"{}\" is already on your NEXUS Calendar for {date_lbl}, {time_range}.{loc_part}",
            ev.title
        )
    } else {
        format!(
            "Done! {} has been added to your NEXUS Calendar for {date_lbl}, {time_range}.{loc_part}{sync_part}",
            ev.title
        )
    }
}

fn parse_iso_date_time(iso: &str) -> (String, String) {
    if let Ok(dt) = DateTime::parse_from_rfc3339(iso.trim()) {
        let local = dt.with_timezone(&Local);
        let today = Local::now().date_naive();
        let d = local.date_naive();
        let date_str = if d == today {
            format!("today ({})", d.format("%b %d"))
        } else if d == today + Duration::days(1) {
            format!("tomorrow ({})", d.format("%b %d"))
        } else {
            d.format("%A, %b %d, %Y").to_string()
        };
        let time_str = local
            .format("%I:%M %p")
            .to_string()
            .trim_start_matches('0')
            .to_string();
        return (date_str, time_str);
    }
    (iso.get(..10).unwrap_or(iso).to_string(), String::new())
}

pub fn extract_calendar_event_at(
    message: &str,
    existing_events: &[CalendarEvent],
    now: DateTime<Local>,
) -> CalendarExtractionResult {
    let lower = message.trim().to_lowercase();

    // Must look like an explicit calendar/meeting/event creation request
    let is_cal_intent = [
        "in the calendar",
        "in calendar",
        "to the calendar",
        "to calendar",
        "on my calendar",
        "add this in the calendar",
        "add this to the calendar",
        "create an event",
        "create event",
        "create a calendar event",
        "add an event",
        "add event",
        "add a calendar event",
        "schedule a meeting",
        "schedule meeting",
        "schedule a call",
        "fix a meeting",
        "arrange a meeting",
        "set up a meeting",
        "calendar me",
        "calendar mein",
    ]
    .iter()
    .any(|p| lower.contains(p));

    if !is_cal_intent {
        return CalendarExtractionResult::NotCalendarCreate;
    }

    // Do not hijack delete/cancel/update/query requests
    if ["delete ", "remove ", "cancel ", "reschedule ", "what ", "check ", "show ", "list "]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return CalendarExtractionResult::NotCalendarCreate;
    }

    let referenced_event = find_referenced_event(&lower, existing_events);
    let explicit_date = extract_date(&lower, now.date_naive());
    let resolved_date = explicit_date.or_else(|| {
        referenced_event
            .as_ref()
            .and_then(|ev| parse_event_naive_date(&ev.start_at))
    });

    let start_time = extract_start_time(&lower);
    let duration_minutes = extract_duration_minutes(&lower).unwrap_or(60);
    let location = extract_location(message, &lower);
    let title = extract_event_title(message);

    if title.is_empty() {
        return CalendarExtractionResult::NeedsClarification(
            "What should I title this calendar event?".to_string(),
        );
    }
    let Some(date) = resolved_date else {
        return CalendarExtractionResult::NeedsClarification(format!(
            "What date should I schedule \"{title}\" for?"
        ));
    };
    let Some(start) = start_time else {
        return CalendarExtractionResult::NeedsClarification(format!(
            "What time should I schedule \"{title}\" on {}?",
            date.format("%b %d")
        ));
    };

    let end = extract_explicit_end_time(&lower, start)
        .unwrap_or_else(|| start + Duration::minutes(duration_minutes));

    let description = referenced_event
        .as_ref()
        .map(|ev| format!("Follow-up after: {}", ev.title))
        .unwrap_or_default();

    CalendarExtractionResult::Ready(ExtractedCalendarEvent {
        title,
        date,
        start_time: start,
        end_time: end,
        duration_minutes,
        location,
        description,
        referenced_event,
    })
}

fn find_referenced_event(lower: &str, existing_events: &[CalendarEvent]) -> Option<CalendarEvent> {
    let has_after = lower.contains("after ") || lower.contains("following ");
    if !has_after || existing_events.is_empty() {
        return None;
    }
    // Score events by how many meaningful words (>= 3 chars) from their title appear in the prompt
    let mut best: Option<(usize, &CalendarEvent)> = None;
    for ev in existing_events {
        let words: Vec<String> = ev
            .title
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 3 && !matches!(*w, "with" | "from" | "the" | "and" | "for"))
            .map(String::from)
            .collect();
        if words.is_empty() {
            continue;
        }
        let matches = words.iter().filter(|w| lower.contains(w.as_str())).count();
        if matches >= 2 || (words.len() == 1 && matches == 1) {
            if best.map(|(b, _)| matches > b).unwrap_or(true) {
                best = Some((matches, ev));
            }
        }
    }
    best.map(|(_, ev)| ev.clone())
}

fn parse_event_naive_date(start_at: &str) -> Option<NaiveDate> {
    let s = start_at.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Local).date_naive());
    }
    if s.len() >= 10 {
        return NaiveDate::parse_from_str(&s[..10], "%Y-%m-%d").ok();
    }
    None
}

fn extract_date(lower: &str, today: NaiveDate) -> Option<NaiveDate> {
    if lower.contains("day after tomorrow") || lower.contains("parso") {
        return Some(today + Duration::days(2));
    }
    if lower.contains("tomorrow")
        || lower == "kal"
        || lower.starts_with("kal ")
        || lower.contains(" kal ")
        || lower.ends_with(" kal")
    {
        return Some(today + Duration::days(1));
    }
    if lower.contains("today")
        || lower == "aaj"
        || lower.starts_with("aaj ")
        || lower.contains(" aaj ")
        || lower.ends_with(" aaj")
    {
        return Some(today);
    }

    // ISO YYYY-MM-DD
    for tok in lower.split_whitespace() {
        let clean = tok.trim_matches(|c: char| !c.is_ascii_digit() && c != '-');
        if clean.len() == 10 && clean.chars().nth(4) == Some('-') {
            if let Ok(d) = NaiveDate::parse_from_str(clean, "%Y-%m-%d") {
                return Some(d);
            }
        }
    }

    // Month name + day OR day + month name
    let months = [
        ("january", 1), ("jan", 1),
        ("february", 2), ("feb", 2),
        ("march", 3), ("mar", 3),
        ("april", 4), ("apr", 4),
        ("may", 5),
        ("june", 6), ("jun", 6),
        ("july", 7), ("jul", 7),
        ("august", 8), ("aug", 8),
        ("september", 9), ("sep", 9), ("sept", 9),
        ("october", 10), ("oct", 10),
        ("november", 11), ("nov", 11),
        ("december", 12), ("dec", 12),
    ];
    let tokens: Vec<String> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();

    for i in 0..tokens.len() {
        if let Some((_, m)) = months.iter().find(|(name, _)| *name == tokens[i]) {
            let day_opt = i
                .checked_sub(1)
                .and_then(|p| parse_day_token(&tokens[p]))
                .or_else(|| tokens.get(i + 1).and_then(|n| parse_day_token(n)));
            if let Some(day) = day_opt {
                let mut year = today.year();
                if let Some(candidate) = NaiveDate::from_ymd_opt(year, *m, day) {
                    if (today - candidate).num_days() > 60 {
                        year += 1;
                    }
                    return NaiveDate::from_ymd_opt(year, *m, day);
                }
            }
        }
    }

    // Weekdays
    let weekdays = [
        ("monday", Weekday::Mon),
        ("tuesday", Weekday::Tue),
        ("wednesday", Weekday::Wed),
        ("thursday", Weekday::Thu),
        ("friday", Weekday::Fri),
        ("saturday", Weekday::Sat),
        ("sunday", Weekday::Sun),
    ];
    for (name, wd) in weekdays {
        if tokens.iter().any(|t| t == name) {
            let cur = today.weekday().num_days_from_monday() as i64;
            let tgt = wd.num_days_from_monday() as i64;
            let mut delta = (tgt - cur).rem_euclid(7);
            if delta == 0 || lower.contains(&format!("next {name}")) {
                delta = 7;
            }
            return Some(today + Duration::days(delta));
        }
    }

    None
}

fn parse_day_token(tok: &str) -> Option<u32> {
    let digits: String = tok.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let d: u32 = digits.parse().ok()?;
    if (1..=31).contains(&d) {
        Some(d)
    } else {
        None
    }
}

fn extract_start_time(lower: &str) -> Option<NaiveTime> {
    let chars: Vec<char> = lower.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start_idx = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == ':') {
                i += 1;
            }
            let num_part: String = chars[start_idx..i].iter().collect();
            let rest: String = chars[i..].iter().take(6).collect();
            let rest_trimmed = rest.trim_start();

            let is_am = rest_trimmed.starts_with("am") || rest_trimmed.starts_with("a.m");
            let is_pm = rest_trimmed.starts_with("pm") || rest_trimmed.starts_with("p.m");

            if let Some((h_str, m_str)) = num_part.split_once(':') {
                if let (Ok(mut h), Ok(m)) = (h_str.parse::<u32>(), m_str.parse::<u32>()) {
                    if m < 60 && h <= 23 {
                        if is_pm && h < 12 {
                            h += 12;
                        } else if is_am && h == 12 {
                            h = 0;
                        }
                        if let Some(t) = NaiveTime::from_hms_opt(h, m, 0) {
                            return Some(t);
                        }
                    }
                }
            } else if is_am || is_pm {
                if let Ok(mut h) = num_part.parse::<u32>() {
                    if (1..=12).contains(&h) {
                        if is_pm && h < 12 {
                            h += 12;
                        } else if is_am && h == 12 {
                            h = 0;
                        }
                        if let Some(t) = NaiveTime::from_hms_opt(h, 0, 0) {
                            return Some(t);
                        }
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    // Hinglish time-of-day defaults when no explicit clock time is given
    if lower.contains("subah") {
        return NaiveTime::from_hms_opt(9, 0, 0);
    }
    if lower.contains("shaam") {
        return NaiveTime::from_hms_opt(18, 0, 0);
    }
    if lower.contains("raat") {
        return NaiveTime::from_hms_opt(21, 0, 0);
    }
    None
}

fn extract_explicit_end_time(lower: &str, start: NaiveTime) -> Option<NaiveTime> {
    for sep in [" to ", " - ", " until ", " till "] {
        if let Some((_, rhs)) = lower.split_once(sep) {
            if let Some(end_t) = extract_start_time(rhs) {
                if end_t > start {
                    return Some(end_t);
                }
            }
        }
    }
    None
}

fn extract_duration_minutes(lower: &str) -> Option<i64> {
    if lower.contains("half an hour") || lower.contains("30 min") {
        return Some(30);
    }
    if lower.contains("one hour") || lower.contains("an hour") || lower.contains("1 hour") || lower.contains("1 hr") {
        return Some(60);
    }
    if lower.contains("two hours") || lower.contains("2 hours") || lower.contains("2 hrs") {
        return Some(120);
    }
    if lower.contains("90 min") || lower.contains("1.5 hour") {
        return Some(90);
    }
    if lower.contains("45 min") {
        return Some(45);
    }
    if lower.contains("15 min") {
        return Some(15);
    }
    None
}

fn extract_location(original: &str, lower: &str) -> String {
    if lower.contains("gmeet") || lower.contains("google meet") {
        return if lower.contains("google meet") {
            "Google Meet".to_string()
        } else {
            "Gmeet".to_string()
        };
    }
    if lower.contains("zoom") {
        return "Zoom".to_string();
    }
    if lower.contains("ms teams") || lower.contains("microsoft teams") {
        return "Microsoft Teams".to_string();
    }
    // Check explicit "at <Place>" that is not a time
    if let Some(idx) = lower.find(" at ") {
        let after = original[idx + 4..].trim();
        let first_char = after.chars().next().unwrap_or(' ');
        if !first_char.is_ascii_digit() {
            let place = after
                .split(['.', ',', '\n'])
                .next()
                .unwrap_or("")
                .trim();
            let place_lower = place.to_lowercase();
            if !place.is_empty()
                && place.len() <= 48
                && !place_lower.contains("calendar")
                && !place_lower.starts_with("tomorrow")
                && !place_lower.starts_with("today")
            {
                return place.to_string();
            }
        }
    }
    String::new()
}

fn extract_event_title(message: &str) -> String {
    let mut work = message.trim().to_string();

    // Remove trailing command clauses
    for tail in [
        "add this in the calendar",
        "add this to the calendar",
        "add it in the calendar",
        "add it to the calendar",
        "add to calendar",
        "add in calendar",
        "put this in the calendar",
        "put on my calendar",
        "in the calendar",
        "to the calendar",
    ] {
        let low = work.to_lowercase();
        if let Some(pos) = low.find(tail) {
            work = work[..pos].trim().trim_end_matches(['.', ',', ' ']).to_string();
        }
    }

    // Remove trailing duration/platform sentences (e.g. ". The meeting is 1 hour long on Gmeet")
    // without breaking honorifics like "Mr. Shakeel" or "Dr. Smith".
    if let Some(nl_pos) = work.find('\n') {
        work = work[..nl_pos].trim().to_string();
    }
    let work_bytes = work.as_bytes();
    let mut sentence_end: Option<usize> = None;
    for idx in 0..work_bytes.len().saturating_sub(1) {
        if work_bytes[idx] == b'.' && work_bytes[idx + 1] == b' ' {
            let prefix_lower = work[..=idx].to_lowercase();
            let is_honorific = ["mr.", "mrs.", "ms.", "dr.", "prof."]
                .iter()
                .any(|h| prefix_lower.ends_with(h));
            if !is_honorific {
                sentence_end = Some(idx);
                break;
            }
        }
    }
    if let Some(pos) = sentence_end {
        work = work[..pos].trim().to_string();
    }

    // Handle "After <ref> I have to <action>"
    let low = work.to_lowercase();
    if low.starts_with("after ") || low.starts_with("following ") {
        for pivot in [" i have to ", " i need to ", " i want to ", " we have to ", ", "] {
            if let Some(idx) = low.find(pivot) {
                work = work[idx + pivot.len()..].trim().to_string();
                break;
            }
        }
    }

    // Strip leading filler verbs
    for prefix in [
        "i have to ",
        "i need to ",
        "schedule a meeting to ",
        "schedule a meeting ",
        "schedule an event called ",
        "add a calendar event called ",
        "add an event called ",
        "create an event called ",
        "create a calendar event called ",
        "add a calendar event ",
        "add an event ",
        "create an event ",
        "schedule a ",
        "fix a meeting with ",
    ] {
        let l = work.to_lowercase();
        if l.starts_with(prefix) {
            let keep_with = prefix == "fix a meeting with ";
            work = if keep_with {
                format!("Meeting with {}", work[prefix.len()..].trim())
            } else {
                work[prefix.len()..].trim().to_string()
            };
            break;
        }
    }

    // Strip trailing date/time/platform fragments from title
    let cut_markers = [
        " day after tomorrow",
        " tomorrow",
        " today",
        " at ",
        " on gmeet",
        " on google meet",
        " on zoom",
        " on monday",
        " on tuesday",
        " on wednesday",
        " on thursday",
        " on friday",
        " on saturday",
        " on sunday",
        " for 1 hour",
        " for 2 hours",
        " for 30 min",
    ];
    let mut cut_at = work.len();
    let work_low = work.to_lowercase();
    for m in cut_markers {
        if let Some(idx) = work_low.find(m) {
            if idx > 2 && idx < cut_at {
                cut_at = idx;
            }
        }
    }
    // Also cut " on <date/digit>" (e.g. "Design Review on 2026-12-22")
    if let Some(idx) = work_low.find(" on ") {
        let after = work_low[idx + 4..].trim_start();
        if idx > 2 && idx < cut_at && after.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            cut_at = idx;
        }
    }
    work = work[..cut_at]
        .trim()
        .trim_matches(|c: char| c == '\'' || c == '"' || c == '.' || c == ',')
        .trim()
        .to_string();

    // Capitalize first character cleanly
    let mut chars = work.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn extract_note_create(message: &str) -> Option<(String, String)> {
    let lower = message.trim().to_lowercase();
    for prefix in ["save a note:", "save note:", "create a note:", "create note:", "take a note:", "note:"] {
        if lower.starts_with(prefix) {
            let rest = message.trim()[prefix.len()..].trim();
            if rest.is_empty() {
                return None;
            }
            let title: String = rest.chars().take(60).collect();
            return Some((title, rest.to_string()));
        }
    }
    None
}

fn resolve_followup_calendar_prompt(
    trimmed: &str,
    recent_history: &[AiMessage],
    now: DateTime<Local>,
) -> Option<String> {
    if recent_history.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();

    // Case A: Bare date/time reply after an assistant calendar clarification
    if let Some(last_assistant) = recent_history.iter().rev().find(|m| m.role == "assistant") {
        let a_low = last_assistant.content.to_lowercase();
        let is_cal_clarification = (a_low.contains("what date should i schedule")
            || a_low.contains("what time should i schedule"))
            && trimmed.split_whitespace().count() <= 5;
        if is_cal_clarification {
            if let Some(prev_user) = recent_history.iter().rev().find(|m| m.role == "user") {
                return Some(format!("{} {}", prev_user.content.trim(), trimmed));
            }
        }
    }

    // Case B: Hinglish follow-up "Aur calendar mein bhi add kar do."
    let is_followup_cal = [
        "aur calendar mein bhi",
        "aur calendar me bhi",
        "calendar mein bhi add",
        "calendar me bhi add",
        "calendar mein bhi daal",
        "calendar me bhi daal",
        "ise calendar mein",
        "ise calendar me",
        "also add to calendar",
        "also add it to the calendar",
    ]
    .iter()
    .any(|p| lower.contains(p));

    if is_followup_cal {
        if let Some(prev_user) = recent_history.iter().rev().find(|m| m.role == "user") {
            if let Some((title, due_opt)) = extract_simple_task_create(&prev_user.content, now) {
                let date_part = due_opt
                    .as_deref()
                    .and_then(|d| d.get(..10))
                    .map(|d| format!(" on {d}"))
                    .unwrap_or_default();
                let time_part = extract_start_time(&lower)
                    .map(|t| format!(" at {}", t.format("%H:%M")))
                    .unwrap_or_default();
                return Some(format!(
                    "Add a calendar event called \"{}\"{date_part}{time_part}",
                    title
                ));
            }
            return Some(format!("{} {}", prev_user.content.trim(), trimmed));
        }
    }

    None
}

fn extract_simple_task_create(message: &str, now: DateTime<Local>) -> Option<(String, Option<String>)> {
    let trimmed = message.trim();
    let lower = trimmed.to_lowercase();
    for prefix in ["add a task to ", "add task to ", "create a task to ", "create task to "] {
        if lower.starts_with(prefix) {
            let rest = trimmed[prefix.len()..].trim();
            if rest.is_empty() {
                return None;
            }
            let date = extract_date(&rest.to_lowercase(), now.date_naive());
            let mut title = rest.to_string();
            for m in [" tomorrow", " today", " day after tomorrow"] {
                if let Some(idx) = title.to_lowercase().find(m) {
                    title = title[..idx].trim().to_string();
                }
            }
            title = title.trim_end_matches('.').trim().to_string();
            if title.is_empty() {
                return None;
            }
            let mut chars = title.chars();
            let cap_title = match chars.next() {
                Some(f) => format!("{}{}", f.to_uppercase(), chars.as_str()),
                None => return None,
            };
            let due_iso = date.map(|d| d.format("%Y-%m-%dT17:00:00").to_string());
            return Some((cap_title, due_iso));
        }
    }

    // Hinglish task creation: "Kal mujhe Studio Dashboard ka UI finish karna hai, task mein daal do."
    let hinglish_markers = [
        "task mein daal do",
        "task me daal do",
        "task mein add kar do",
        "task me add kar do",
        "task bana do",
        "task mein daal",
        "task me daal",
        "tasks mein daal",
    ];
    for marker in hinglish_markers {
        if let Some(pos) = lower.find(marker) {
            let mut body = trimmed[..pos]
                .trim()
                .trim_end_matches([',', '.', ' '])
                .to_string();
            let date = extract_date(&lower, now.date_naive());
            let time = extract_start_time(&lower);
            for lead in ["kal mujhe ", "aaj mujhe ", "parso mujhe ", "mujhe ", "kal ", "aaj ", "parso "] {
                let b_low = body.to_lowercase();
                if b_low.starts_with(lead) {
                    body = body[lead.len()..].trim().to_string();
                    break;
                }
            }
            for tail in [" karna hai", " karni hai", " hai"] {
                let b_low = body.to_lowercase();
                if b_low.ends_with(tail) && body.len() > tail.len() + 3 {
                    if tail == " hai" {
                        body = body[..body.len() - tail.len()].trim().to_string();
                    }
                    break;
                }
            }
            if body.is_empty() {
                return None;
            }
            let mut chars = body.chars();
            let cap_title = match chars.next() {
                Some(f) => format!("{}{}", f.to_uppercase(), chars.as_str()),
                None => return None,
            };
            let due_iso = date.map(|d| {
                let t_str = time
                    .map(|t| t.format("%H:%M:%S").to_string())
                    .unwrap_or_else(|| "17:00:00".to_string());
                format!("{}T{t_str}", d.format("%Y-%m-%d"))
            });
            return Some((cap_title, due_iso));
        }
    }
    None
}

fn try_execute_duration_event(
    conn: &Connection,
    trimmed: &str,
    conversation_id: &str,
    request_id: &str,
    operation_id: Option<&str>,
    google_cal_connected: bool,
    now: DateTime<Local>,
) -> Result<Option<DeterministicActionOutcome>, String> {
    let lower = trimmed.to_lowercase();
    // Skip questions (availability / lookup queries belong to deterministic.rs)
    if lower.ends_with('?')
        || lower.starts_with("am i ")
        || lower.starts_with("how long")
        || lower.starts_with("when does")
        || lower.starts_with("when is")
        || lower.starts_with("what is")
        || lower.starts_with("check ")
        || lower.starts_with("show ")
    {
        return Ok(None);
    }

    let has_duration_keyword = [
        "vacation",
        "holiday",
        "leave",
        "travel",
        "travelling",
        "traveling",
        "trip",
        "exam",
        "exams",
        "out of office",
        "i'll be free",
        "i will be free",
        "i am free",
        "unavailable",
        "on break",
    ]
    .iter()
    .any(|k| lower.contains(k));

    let has_from_to = lower.contains("from ")
        && (lower.contains(" to ") || lower.contains(" until ") || lower.contains(" till "));
    let has_relative_span = lower.contains("for a week")
        || lower.contains("for 1 week")
        || lower.contains("for 2 weeks")
        || lower.contains("for a month")
        || lower.contains("for two weeks");

    if !has_duration_keyword && !has_from_to {
        return Ok(None);
    }
    if !has_from_to && !has_relative_span && !has_duration_keyword {
        return Ok(None);
    }

    // Avoid hijacking single-meeting creation like "Add a meeting from 2 PM to 3 PM"
    if (lower.contains(" am") || lower.contains(" pm")) && !has_duration_keyword {
        return Ok(None);
    }

    let today = now.date_naive();
    let (event_type, availability, default_title) = if lower.contains("vacation") || lower.contains("holiday") {
        ("vacation", "out_of_office", "Vacation")
    } else if lower.contains("leave") || lower.contains("out of office") {
        ("leave", "out_of_office", "Leave")
    } else if lower.contains("travel") || lower.contains("trip") {
        ("travel", "out_of_office", "Travel")
    } else if lower.contains("exam") {
        ("exam", "busy", "Exams")
    } else if lower.contains("i'll be free") || lower.contains("i will be free") || lower.contains("i am free") {
        ("availability", "free", "Available")
    } else {
        ("focus", "busy", "Duration Event")
    };

    let (start_opt, end_opt) = parse_date_range(&lower, today);

    // If user states a duration/leave/travel event with only a start date or no end date, ask concisely.
    let (start_date, inclusive_end) = match (start_opt, end_opt) {
        (Some(s), Some(e)) => (s, e.max(s)),
        (Some(s), None) if has_duration_keyword => {
            return Ok(Some(DeterministicActionOutcome {
                reply: format!(
                    "Got it — \"{}\" starts on {}. What end date should I use?",
                    extract_duration_title(trimmed, default_title),
                    s.format("%b %d, %Y")
                ),
                executed_actions: Vec::new(),
                needs_google_calendar_sync: false,
                needs_google_tasks_sync: false,
                clarification_only: true,
                diagnostics_stage: "duration_clarification_needed",
            }));
        }
        (None, None) if has_duration_keyword && (lower.contains("next month") || lower.contains("on leave") || lower.contains("vacation") || lower.contains("travelling") || lower.contains("traveling")) => {
            return Ok(Some(DeterministicActionOutcome {
                reply: format!(
                    "Sure! What start and end dates should I mark for \"{}\"?",
                    extract_duration_title(trimmed, default_title)
                ),
                executed_actions: Vec::new(),
                needs_google_calendar_sync: false,
                needs_google_tasks_sync: false,
                clarification_only: true,
                diagnostics_stage: "duration_clarification_needed",
            }));
        }
        _ => return Ok(None),
    };

    let title = extract_duration_title(trimmed, default_title);
    let location = extract_location(trimmed, &lower);
    let exclusive_end = inclusive_end + Duration::days(1);
    let start_iso = start_date.format("%Y-%m-%d").to_string();
    let end_iso = exclusive_end.format("%Y-%m-%d").to_string();

    let semantic_key = format!(
        "create_duration_event:{}:{}:{}",
        title.to_lowercase(),
        start_iso,
        end_iso
    );
    if let Some(op) = repository::get_ai_operation_by_key(conn, &semantic_key)? {
        if op.status == "verified_local" {
            if let Some(ref eid) = op.entity_id {
                if let Ok(existing_ev) = repository::get_event(conn, eid) {
                    return Ok(Some(DeterministicActionOutcome {
                        reply: format_verified_event_reply(&existing_ev, &op.sync_status, true),
                        executed_actions: vec![ExecutedAiAction {
                            action_type: "duplicate_prevented".into(),
                            entity_type: "event".into(),
                            entity_id: existing_ev.id,
                            title: existing_ev.title,
                            summary: op.summary,
                            undoable: false,
                            sync_target: Some("google_calendar".into()),
                            sync_status: Some(op.sync_status),
                        }],
                        needs_google_calendar_sync: false,
                        needs_google_tasks_sync: false,
                        clarification_only: false,
                        diagnostics_stage: "idempotent_replay",
                    }));
                }
            }
        }
    }

    let created = repository::create_event(
        conn,
        CreateEventInput {
            title: title.clone(),
            description: Some(String::new()),
            start_at: start_iso.clone(),
            end_at: Some(end_iso.clone()),
            location: Some(location),
            event_type: Some(event_type.into()),
            event_kind: Some("duration".into()),
            availability: Some(availability.into()),
            all_day: Some(true),
            project_id: None,
        },
    )?;
    let verified = repository::get_event(conn, &created.id)?;
    let sync_status = if google_cal_connected {
        "pending"
    } else {
        "local_only"
    };
    let days = (inclusive_end - start_date).num_days() + 1;
    let summary = format!(
        "Created duration event '{}' ({} to {}, {} days)",
        verified.title, start_iso, inclusive_end.format("%Y-%m-%d"), days
    );
    let _ = repository::record_ai_operation(
        conn,
        &semantic_key,
        Some(conversation_id),
        Some(request_id),
        "create_event",
        "event",
        Some(&verified.id),
        "verified_local",
        sync_status,
        &summary,
        None,
    );
    if let Some(op_id) = operation_id.map(str::trim).filter(|s| !s.is_empty()) {
        let _ = repository::record_ai_operation(
            conn,
            op_id,
            Some(conversation_id),
            Some(request_id),
            "create_event",
            "event",
            Some(&verified.id),
            "verified_local",
            sync_status,
            &summary,
            None,
        );
    }

    Ok(Some(DeterministicActionOutcome {
        reply: format_verified_event_reply(&verified, sync_status, false),
        executed_actions: vec![ExecutedAiAction {
            action_type: "create_event".into(),
            entity_type: "event".into(),
            entity_id: verified.id,
            title: verified.title.clone(),
            summary,
            undoable: true,
            sync_target: Some("google_calendar".into()),
            sync_status: Some(sync_status.into()),
        }],
        needs_google_calendar_sync: google_cal_connected,
        needs_google_tasks_sync: false,
        clarification_only: false,
        diagnostics_stage: "deterministic_verified",
    }))
}

fn parse_single_date_token(fragment: &str, reference: NaiveDate) -> Option<NaiveDate> {
    let f = fragment.trim().trim_end_matches(['.', ',', '!', '?']);
    if f.is_empty() {
        return None;
    }
    if f.contains("today") {
        return Some(reference);
    }
    if f.contains("tomorrow") {
        return Some(reference + Duration::days(1));
    }
    // Check explicit ISO date
    for tok in f.split_whitespace() {
        let cleaned = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
        if cleaned.len() == 10 {
            if let Ok(d) = NaiveDate::parse_from_str(cleaned, "%Y-%m-%d") {
                return Some(d);
            }
        }
    }
    // Check month name + day (e.g. "18 december", "5 january")
    let months = [
        ("january", 1), ("jan", 1), ("february", 2), ("feb", 2),
        ("march", 3), ("mar", 3), ("april", 4), ("apr", 4),
        ("may", 5), ("june", 6), ("jun", 6), ("july", 7), ("jul", 7),
        ("august", 8), ("aug", 8), ("september", 9), ("sep", 9), ("sept", 9),
        ("october", 10), ("oct", 10), ("november", 11), ("nov", 11),
        ("december", 12), ("dec", 12),
    ];
    let tokens: Vec<&str> = f
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    for i in 0..tokens.len() {
        if let Some((_, m)) = months.iter().find(|(n, _)| *n == tokens[i]) {
            let day_opt = i
                .checked_sub(1)
                .and_then(|p| tokens[p].parse::<u32>().ok())
                .or_else(|| tokens.get(i + 1).and_then(|n| n.parse::<u32>().ok()));
            if let Some(day) = day_opt.filter(|d| (1..=31).contains(d)) {
                let explicit_year = tokens
                    .iter()
                    .find_map(|t| if t.len() == 4 { t.parse::<i32>().ok() } else { None });
                let year = explicit_year.unwrap_or_else(|| {
                    if *m < reference.month() {
                        reference.year() + 1
                    } else {
                        reference.year()
                    }
                });
                return NaiveDate::from_ymd_opt(year, *m, day);
            }
        }
    }
    // Check weekday name
    let weekdays = [
        ("monday", Weekday::Mon), ("tuesday", Weekday::Tue), ("wednesday", Weekday::Wed),
        ("thursday", Weekday::Thu), ("friday", Weekday::Fri), ("saturday", Weekday::Sat),
        ("sunday", Weekday::Sun),
    ];
    for (name, wd) in weekdays {
        if f.contains(name) {
            let current = reference.weekday().num_days_from_monday() as i64;
            let target = wd.num_days_from_monday() as i64;
            let mut diff = (target - current + 7) % 7;
            if diff == 0 {
                diff = 7;
            }
            return Some(reference + Duration::days(diff));
        }
    }
    None
}

fn parse_date_range(lower: &str, today: NaiveDate) -> (Option<NaiveDate>, Option<NaiveDate>) {
    // 1. "from <start> to|until|till <end>"
    if let Some(from_idx) = lower.find("from ") {
        let after_from = &lower[from_idx + 5..];
        for sep in [" to ", " until ", " till "] {
            if let Some(sep_idx) = after_from.find(sep) {
                let start_part = &after_from[..sep_idx];
                let end_part = &after_from[sep_idx + sep.len()..];
                if let Some(s) = parse_single_date_token(start_part, today) {
                    let e = parse_single_date_token(end_part, s);
                    return (Some(s), e);
                }
            }
        }
        // Check relative span like "from Dubai for a week"
        if after_from.contains("for a week") || after_from.contains("for 1 week") {
            let s = parse_single_date_token(after_from, today).unwrap_or(today);
            return (Some(s), Some(s + Duration::days(6)));
        }
        if after_from.contains("for 2 weeks") || after_from.contains("for two weeks") {
            let s = parse_single_date_token(after_from, today).unwrap_or(today);
            return (Some(s), Some(s + Duration::days(13)));
        }
        // Only a start date after "from"
        if let Some(s) = parse_single_date_token(after_from, today) {
            return (Some(s), None);
        }
    }

    // 2. Relative span without "from"
    if lower.contains("for a week") || lower.contains("for 1 week") {
        let s = parse_single_date_token(lower, today).unwrap_or(today);
        return (Some(s), Some(s + Duration::days(6)));
    }
    if lower.contains("for 2 weeks") || lower.contains("for two weeks") {
        let s = parse_single_date_token(lower, today).unwrap_or(today);
        return (Some(s), Some(s + Duration::days(13)));
    }

    // 3. Single explicit date (missing end date)
    if let Some(s) = parse_single_date_token(lower, today) {
        return (Some(s), None);
    }

    (None, None)
}

fn extract_duration_title(message: &str, default_title: &str) -> String {
    let mut work = message.trim().trim_end_matches(['.', '!', '?']).to_string();
    let lower = work.to_lowercase();
    for cut in [" from ", " is from ", " run from ", " starts ", " starting ", " for a week", " for 2 weeks", " next month"] {
        if let Some(idx) = lower.find(cut) {
            work = work[..idx].trim().to_string();
            break;
        }
    }
    for prefix in [
        "my ",
        "i'll be ",
        "i will be ",
        "i am on ",
        "i'm on ",
        "i am ",
        "i'm ",
        "mark ",
        "add ",
    ] {
        let wlow = work.to_lowercase();
        if wlow.starts_with(prefix) {
            work = work[prefix.len()..].trim().to_string();
            break;
        }
    }
    for tail in [" is", " are", " will be"] {
        let wlow = work.to_lowercase();
        if wlow.ends_with(tail) {
            work = work[..work.len() - tail.len()].trim().to_string();
        }
    }
    if work.is_empty() || work.len() < 3 {
        return default_title.to_string();
    }
    let mut chars = work.chars();
    match chars.next() {
        Some(f) => format!("{}{}", f.to_uppercase(), chars.as_str()),
        None => default_title.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use chrono::TimeZone;

    #[test]
    fn extracts_shakeel_gmeet_event_with_tomorrow_and_followup_reference() {
        let now = Local.with_ymd_and_hms(2026, 12, 18, 22, 11, 0).unwrap();
        let existing = vec![CalendarEvent {
            id: "evt_bilal".into(),
            title: "Follow up with Mr. Bilal".into(),
            description: String::new(),
            start_at: "2026-12-19T10:00:00+04:00".into(),
            end_at: Some("2026-12-19T11:00:00+04:00".into()),
            location: String::new(),
            event_type: "meeting".into(),
            event_kind: "single".into(),
            availability: "busy".into(),
            all_day: false,
            project_id: None,
            created_at: String::new(),
            updated_at: String::new(),
        }];

        let msg = "After Follow up from Mr Bilal I have to call Mr. Shakeel tomorrow at 11:30 AM. The meeting is 1 hour long on Gmeet. Add this in the calendar.";
        match extract_calendar_event_at(msg, &existing, now) {
            CalendarExtractionResult::Ready(ev) => {
                assert_eq!(ev.title, "Call Mr. Shakeel");
                assert_eq!(ev.date, NaiveDate::from_ymd_opt(2026, 12, 19).unwrap());
                assert_eq!(ev.start_time, NaiveTime::from_hms_opt(11, 30, 0).unwrap());
                assert_eq!(ev.end_time, NaiveTime::from_hms_opt(12, 30, 0).unwrap());
                assert_eq!(ev.duration_minutes, 60);
                assert_eq!(ev.location, "Gmeet");
                assert!(ev.description.contains("Follow up with Mr. Bilal"));
            }
            other => panic!("Expected Ready, got {other:?}"),
        }

        // Also when "tomorrow" is omitted, resolve date from referenced event "Follow up with Mr. Bilal"
        let msg_no_date = "After Follow up from Mr Bilal I have to call Mr. Shakeel at 11:30 AM. The meeting is 1 hour long on Gmeet. Add this in the calendar.";
        match extract_calendar_event_at(msg_no_date, &existing, now) {
            CalendarExtractionResult::Ready(ev) => {
                assert_eq!(ev.title, "Call Mr. Shakeel");
                assert_eq!(ev.date, NaiveDate::from_ymd_opt(2026, 12, 19).unwrap());
                assert_eq!(ev.start_time, NaiveTime::from_hms_opt(11, 30, 0).unwrap());
            }
            other => panic!("Expected Ready from referenced event date, got {other:?}"),
        }
    }

    #[test]
    fn parses_24h_explicit_date_missing_date_and_missing_time() {
        let now = Local.with_ymd_and_hms(2026, 12, 18, 12, 0, 0).unwrap();

        match extract_calendar_event_at(
            "Create an event called Design Review on 2026-12-22 at 14:30 for 30 minutes.",
            &[],
            now,
        ) {
            CalendarExtractionResult::Ready(ev) => {
                assert_eq!(ev.title, "Design Review");
                assert_eq!(ev.date, NaiveDate::from_ymd_opt(2026, 12, 22).unwrap());
                assert_eq!(ev.start_time, NaiveTime::from_hms_opt(14, 30, 0).unwrap());
                assert_eq!(ev.end_time, NaiveTime::from_hms_opt(15, 0, 0).unwrap());
            }
            other => panic!("Expected Ready, got {other:?}"),
        }

        match extract_calendar_event_at("Add an event called Team Sync at 3 PM in the calendar", &[], now) {
            CalendarExtractionResult::NeedsClarification(q) => assert!(q.contains("date")),
            other => panic!("Expected NeedsClarification for date, got {other:?}"),
        }

        match extract_calendar_event_at("Add an event called Team Sync tomorrow in the calendar", &[], now) {
            CalendarExtractionResult::NeedsClarification(q) => assert!(q.contains("time")),
            other => panic!("Expected NeedsClarification for time, got {other:?}"),
        }
    }

    #[test]
    fn deterministic_save_verifies_sqlite_and_prevents_duplicates() {
        let conn = Connection::open_in_memory().unwrap();
        db::init_connection(&conn).unwrap();
        let now = Local.with_ymd_and_hms(2026, 12, 18, 22, 11, 0).unwrap();

        let prompt = "After Follow up from Mr Bilal I have to call Mr. Shakeel tomorrow at 11:30 AM. The meeting is 1 hour long on Gmeet. Add this in the calendar.";
        let first = try_execute_deterministic_action_at(
            &conn,
            prompt,
            &[],
            "conv_1",
            "req_1",
            Some("op_123"),
            true,
            false,
            now,
        )
        .unwrap()
        .expect("should execute deterministically");

        assert_eq!(first.executed_actions.len(), 1);
        assert_eq!(first.executed_actions[0].action_type, "create_event");
        assert_eq!(first.executed_actions[0].sync_status.as_deref(), Some("pending"));
        assert!(first.needs_google_calendar_sync);
        assert!(first.reply.contains("Call Mr. Shakeel"));
        assert!(first.reply.contains("11:30 AM"));
        assert!(first.reply.contains("12:30 PM"));
        assert!(first.reply.contains("Gmeet"));
        assert!(first.reply.contains("Google Calendar sync is pending"));

        let eid = &first.executed_actions[0].entity_id;
        let saved = repository::get_event(&conn, eid).unwrap();
        assert_eq!(saved.title, "Call Mr. Shakeel");
        assert_eq!(saved.location, "Gmeet");

        // Retry with same operation_id -> idempotent replay, no duplicate!
        let replay = try_execute_deterministic_action_at(
            &conn,
            prompt,
            &[],
            "conv_1",
            "req_2",
            Some("op_123"),
            true,
            false,
            now,
        )
        .unwrap()
        .unwrap();
        assert_eq!(replay.executed_actions[0].action_type, "duplicate_prevented");
        assert!(!replay.needs_google_calendar_sync);

        // Edited/resubmitted prompt with different operation_id but same title+time -> duplicate prevented!
        let edited_resubmit = try_execute_deterministic_action_at(
            &conn,
            prompt,
            &[],
            "conv_1",
            "req_3",
            Some("op_456"),
            true,
            false,
            now,
        )
        .unwrap()
        .unwrap();
        assert_eq!(edited_resubmit.executed_actions[0].action_type, "duplicate_prevented");

        let all_events = repository::list_events(&conn).unwrap();
        assert_eq!(
            all_events
                .iter()
                .filter(|e| e.title == "Call Mr. Shakeel")
                .count(),
            1
        );
    }

    #[test]
    fn hinglish_task_and_followup_calendar_and_tomorrow_resolve_without_llm() {
        let conn = Connection::open_in_memory().unwrap();
        db::init_connection(&conn).unwrap();
        let now = Local.with_ymd_and_hms(2026, 12, 18, 22, 30, 0).unwrap();

        let task_prompt = "Kal mujhe Studio Dashboard ka UI finish karna hai, task mein daal do.";
        let res = try_execute_deterministic_action_at(
            &conn,
            task_prompt,
            &[],
            "conv_h1",
            "req_h1",
            Some("op_h1"),
            false,
            false,
            now,
        )
        .unwrap()
        .expect("Hinglish task should execute deterministically");
        assert_eq!(res.executed_actions[0].action_type, "create_task");
        assert!(res.reply.contains("Studio Dashboard ka UI finish karna"));
        assert!(res.reply.contains("2026-12-19"));

        let hist = vec![
            AiMessage {
                id: "m1".into(),
                conversation_id: "conv_h1".into(),
                role: "user".into(),
                content: task_prompt.into(),
                model: None,
                parent_message_id: None,
                created_at: String::new(),
            },
            AiMessage {
                id: "m2".into(),
                conversation_id: "conv_h1".into(),
                role: "assistant".into(),
                content: res.reply.clone(),
                model: None,
                parent_message_id: None,
                created_at: String::new(),
            },
        ];

        // Follow-up: "Aur calendar mein bhi add kar do." -> asks ONLY for missing start time
        let followup = try_execute_deterministic_action_at(
            &conn,
            "Aur calendar mein bhi add kar do.",
            &hist,
            "conv_h1",
            "req_h2",
            None,
            false,
            false,
            now,
        )
        .unwrap()
        .expect("Follow-up calendar request should resolve deterministically");
        assert!(followup.clarification_only);
        assert!(followup.reply.contains("What time"));
        assert!(followup.reply.contains("Studio Dashboard"));

        // Bare "Tomorrow" after date clarification resolves deterministically
        let clar_hist = vec![
            AiMessage {
                id: "m3".into(),
                conversation_id: "conv_h2".into(),
                role: "user".into(),
                content: "Add an event called Team Sync at 3 PM in the calendar".into(),
                model: None,
                parent_message_id: None,
                created_at: String::new(),
            },
            AiMessage {
                id: "m4".into(),
                conversation_id: "conv_h2".into(),
                role: "assistant".into(),
                content: "What date should I schedule \"Team Sync\" for?".into(),
                model: None,
                parent_message_id: None,
                created_at: String::new(),
            },
        ];
        let bare_tomorrow = try_execute_deterministic_action_at(
            &conn,
            "Tomorrow",
            &clar_hist,
            "conv_h2",
            "req_h3",
            Some("op_h3"),
            false,
            false,
            now,
        )
        .unwrap()
        .expect("Bare Tomorrow follow-up should create the event");
        assert_eq!(bare_tomorrow.executed_actions[0].action_type, "create_event");
        assert!(bare_tomorrow.reply.contains("Team Sync"));
    }

    #[test]
    fn compound_hinglish_task_and_calendar_in_single_message() {
        let conn = Connection::open_in_memory().unwrap();
        db::init_connection(&conn).unwrap();
        let now = Local.with_ymd_and_hms(2026, 12, 18, 23, 0, 0).unwrap();

        // Without time: saves & verifies task, asks once for calendar time
        let prompt_no_time = "Kal mujhe Studio Dashboard ka UI finish karna hai, task mein daal do. Aur calendar mein bhi add kar do.";
        let out1 = try_execute_deterministic_action_at(
            &conn,
            prompt_no_time,
            &[],
            "conv_c1",
            "req_c1",
            None,
            false,
            false,
            now,
        )
        .unwrap()
        .expect("Compound prompt should execute deterministically");
        assert_eq!(out1.executed_actions.len(), 1);
        assert_eq!(out1.executed_actions[0].action_type, "create_task");
        assert!(out1.reply.contains("What time"));

        // With time: saves & verifies BOTH task AND calendar event
        let prompt_with_time = "Kal mujhe Studio Dashboard ka UI finish karna hai, task mein daal do. Aur calendar mein bhi 4 PM pe add kar do.";
        let out2 = try_execute_deterministic_action_at(
            &conn,
            prompt_with_time,
            &[],
            "conv_c2",
            "req_c2",
            None,
            false,
            false,
            now,
        )
        .unwrap()
        .expect("Compound prompt with time should save both");
        assert_eq!(out2.executed_actions.len(), 2);
        assert_eq!(out2.executed_actions[0].action_type, "duplicate_prevented"); // Task already created above!
        assert_eq!(out2.executed_actions[1].action_type, "create_event");
        assert!(out2.reply.contains("4:00 PM"));
    }

    #[test]
    fn duration_event_nl_creates_range_and_asks_when_end_missing() {
        let conn = Connection::open_in_memory().unwrap();
        db::init_connection(&conn).unwrap();
        conn.execute("DELETE FROM calendar_events", []).unwrap();
        let now = Local.with_ymd_and_hms(2026, 12, 16, 10, 0, 0).unwrap();

        // 1. Explicit date range across year boundary
        let out = try_execute_deterministic_action_at(
            &conn,
            "My winter vacation is from 18 December to 5 January.",
            &[],
            "conv_dur",
            "req_dur_1",
            Some("op_dur_1"),
            false,
            false,
            now,
        )
        .unwrap()
        .expect("should execute duration event");
        assert!(!out.clarification_only);
        assert!(out.reply.contains("19 days"));
        assert!(out.reply.contains("Jan 05, 2027"));
        let evs = repository::list_events(&conn).unwrap();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].event_kind, "duration");
        assert_eq!(evs[0].availability, "out_of_office");
        assert_eq!(evs[0].start_at, "2026-12-18");
        // Exclusive end stored in SQLite for Google Calendar compatibility
        assert_eq!(evs[0].end_at.as_deref(), Some("2027-01-06"));

        // 2. Relative span with Free availability
        let out_free = try_execute_deterministic_action_at(
            &conn,
            "I'll be free from Monday until Friday.",
            &[],
            "conv_dur",
            "req_dur_2",
            Some("op_dur_2"),
            false,
            false,
            now,
        )
        .unwrap()
        .expect("should execute free duration event");
        assert!(!out_free.clarification_only);
        assert!(out_free.reply.contains("Free"));

        // 3. Missing end date -> asks concisely instead of inventing one
        let out_ask = try_execute_deterministic_action_at(
            &conn,
            "I am on leave next month.",
            &[],
            "conv_dur",
            "req_dur_3",
            None,
            false,
            false,
            now,
        )
        .unwrap()
        .expect("should ask for missing dates");
        assert!(out_ask.clarification_only);
    }
}
