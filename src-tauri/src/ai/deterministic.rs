use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime};
use rusqlite::Connection;

use crate::ai::intent::ResolvedMode;
use crate::db::repository;
use crate::models::{AiMessage, CalendarEvent, Task};

/// Attempts to answer straightforward read-only database queries deterministically
/// without invoking Ollama, eliminating latency and reasoning leakage.
pub fn try_deterministic_reply(
    conn: &Connection,
    message: &str,
    resolved_mode: ResolvedMode,
) -> Result<Option<String>, String> {
    try_deterministic_reply_with_history(conn, message, &[], resolved_mode)
}

pub fn try_deterministic_reply_with_history(
    conn: &Connection,
    message: &str,
    recent_history: &[AiMessage],
    resolved_mode: ResolvedMode,
) -> Result<Option<String>, String> {
    try_deterministic_reply_at(conn, message, recent_history, resolved_mode, Local::now())
}

pub fn try_deterministic_reply_at(
    conn: &Connection,
    message: &str,
    recent_history: &[AiMessage],
    resolved_mode: ResolvedMode,
    now: DateTime<Local>,
) -> Result<Option<String>, String> {
    // Deep mode explicitly asks for multi-domain synthesis/reasoning; don't short-circuit it.
    if resolved_mode == ResolvedMode::Deep {
        return Ok(None);
    }

    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let lower = trimmed.to_lowercase();
    let word_count = lower.split_whitespace().count();
    if word_count > 14 {
        return Ok(None);
    }

    // Never short-circuit analytical, planning, or mutation requests.
    let complex_or_write_markers = [
        "analyze",
        "analyse",
        "strategy",
        "plan ",
        "prioritize",
        "compare",
        "why ",
        "how should",
        "suggest",
        "recommend",
        "create ",
        "add ",
        "schedule ",
        "book ",
        "fix ",
        "delete ",
        "remove ",
        "cancel ",
        "edit ",
        "update ",
        "complete ",
        "finish ",
        "mark ",
        "remind ",
        "banao",
        "daal",
        "kar do",
        "karle",
    ];
    if complex_or_write_markers.iter().any(|m| lower.contains(m)) {
        return Ok(None);
    }

    if let Some(greeting) = try_fast_greeting(&lower) {
        return Ok(Some(greeting));
    }

    if is_schedule_lookup(&lower) {
        return Ok(Some(format_schedule_reply(conn, &lower, now)?));
    }
    if let Some(entity_reply) = try_calendar_entity_lookup(conn, &lower, recent_history, now)? {
        return Ok(Some(entity_reply));
    }
    if is_tasks_lookup(&lower) {
        return Ok(Some(format_tasks_reply(conn, &lower, now)?));
    }
    if is_projects_lookup(&lower) {
        return Ok(Some(format_projects_reply(conn)?));
    }

    Ok(None)
}

fn extract_entity_keywords(text: &str) -> Vec<String> {
    let stopwords = [
        "the", "and", "for", "with", "that", "this", "what", "which", "when", "where",
        "how", "long", "many", "days", "until", "till", "does", "did", "end", "ends",
        "finish", "finishes", "start", "starts", "time", "date", "calendar", "marked",
        "mark", "have", "has", "about", "from", "your", "mine", "my", "on", "in", "at",
        "december", "january", "february", "march", "april", "may", "june", "july",
        "august", "september", "october", "november", "event", "events", "please",
    ];
    let mut out = Vec::new();
    for tok in text
        .to_lowercase()
        .replace("'s", " ")
        .split(|c: char| !c.is_alphanumeric())
    {
        if tok.len() >= 3 && !stopwords.contains(&tok) && !tok.chars().all(|c| c.is_ascii_digit()) {
            if !out.iter().any(|x| x == tok) {
                out.push(tok.to_string());
            }
        }
    }
    out
}

fn extract_explicit_calendar_date(lower: &str, today: NaiveDate) -> Option<NaiveDate> {
    let months = [
        ("january", 1), ("jan", 1), ("february", 2), ("feb", 2),
        ("march", 3), ("mar", 3), ("april", 4), ("apr", 4),
        ("may", 5), ("june", 6), ("jun", 6), ("july", 7), ("jul", 7),
        ("august", 8), ("aug", 8), ("september", 9), ("sep", 9), ("sept", 9),
        ("october", 10), ("oct", 10), ("november", 11), ("nov", 11),
        ("december", 12), ("dec", 12),
    ];
    let tokens: Vec<&str> = lower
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
                return NaiveDate::from_ymd_opt(today.year(), *m, day);
            }
        }
    }
    None
}

fn parse_any_datetime(raw: &str) -> Option<(NaiveDate, Option<NaiveDateTime>, bool)> {
    let s = raw.trim();
    if s.len() == 10 {
        return NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .ok()
            .map(|d| (d, None, true));
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        let local = dt.with_timezone(&Local);
        return Some((local.date_naive(), Some(local.naive_local()), false));
    }
    for fmt in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some((ndt.date(), Some(ndt), false));
        }
    }
    if s.len() >= 10 {
        return NaiveDate::parse_from_str(&s[..10], "%Y-%m-%d")
            .ok()
            .map(|d| (d, None, true));
    }
    None
}

fn format_event_duration_answer(
    ev: &CalendarEvent,
    all_events: &[CalendarEvent],
    now: DateTime<Local>,
) -> String {
    let today = now.date_naive();
    let Some((start_date, start_dt_opt, is_all_day)) = parse_any_datetime(&ev.start_at) else {
        return format!("I found \"{}\" in your NEXUS Calendar, but its start date couldn't be parsed.", ev.title);
    };
    let start_label = if let Some(sdt) = start_dt_opt {
        format!(
            "{} at {}",
            start_date.format("%b %d, %Y"),
            sdt.format("%I:%M %p").to_string().trim_start_matches('0')
        )
    } else {
        format!("{} (all day)", start_date.format("%b %d, %Y"))
    };

    let loc_note = if ev.location.trim().is_empty() {
        String::new()
    } else {
        format!(" · Location: {}", ev.location.trim())
    };
    let desc_note = if ev.description.trim().is_empty() {
        String::new()
    } else {
        format!(" ({})", ev.description.trim())
    };

    let duration_line = match ev.end_at.as_deref().filter(|s| !s.trim().is_empty()).and_then(parse_any_datetime) {
        None => "It does not have an end date or end time saved in your calendar. What end date should I use?".to_string(),
        Some((end_date, end_dt_opt, end_all_day)) => {
            if is_all_day || end_all_day {
                let days = (end_date - start_date).num_days().max(1);
                let inclusive_end = if end_date > start_date {
                    end_date - Duration::days(1)
                } else {
                    start_date
                };
                if inclusive_end == start_date {
                    format!(
                        "Duration: 1 day (all day on {}).",
                        start_date.format("%b %d, %Y")
                    )
                } else {
                    format!(
                        "Duration: {days} days (from {} to {}, inclusive).",
                        start_date.format("%b %d, %Y"),
                        inclusive_end.format("%b %d, %Y")
                    )
                }
            } else if let (Some(sdt), Some(edt)) = (start_dt_opt, end_dt_opt) {
                let mins = (edt - sdt).num_minutes();
                if mins <= 0 {
                    "No end duration is set (end time equals start time).".to_string()
                } else {
                    let days = mins / (24 * 60);
                    let rem_mins = mins % (24 * 60);
                    let hours = rem_mins / 60;
                    let m = rem_mins % 60;
                    let dur_text = if days > 0 {
                        format!("{days}d {hours}h {m}m")
                    } else if hours > 0 && m > 0 {
                        format!("{hours}h {m}m")
                    } else if hours > 0 {
                        format!("{hours} hour(s)")
                    } else {
                        format!("{m} minute(s)")
                    };
                    format!(
                        "Duration: {dur_text} (ends {} at {}).",
                        end_date.format("%b %d, %Y"),
                        edt.format("%I:%M %p").to_string().trim_start_matches('0')
                    )
                }
            } else {
                format!("Ends on {}.", end_date.format("%b %d, %Y"))
            }
        }
    };

    let days_until = (start_date - today).num_days();
    let countdown_note = if days_until == 0 {
        " It starts today.".to_string()
    } else if days_until == 1 {
        " It starts tomorrow.".to_string()
    } else if days_until > 1 {
        format!(" That is in {days_until} days.")
    } else {
        String::new()
    };

    // If the event is only a "Started" marker (e.g. "Winter Vacation Started"), be explicit and honest.
    let title_low = ev.title.to_lowercase();
    let mut marker_note = String::new();
    if title_low.contains("started") || title_low.contains("starting") {
        marker_note.push_str(
            "\n\nNote: This calendar entry only marks when it started — no separate end event is saved in NEXUS Calendar."
        );
        if let Some(next_milestone) = all_events.iter().filter_map(|other| {
            if other.id == ev.id {
                return None;
            }
            let (od, _, _) = parse_any_datetime(&other.start_at)?;
            let olow = other.title.to_lowercase();
            let gap = (od - start_date).num_days();
            if gap > 0 && gap <= 60 && (olow.contains("university") || olow.contains("school") || olow.contains("end") || olow.contains("resume")) {
                Some((gap, od, other))
            } else {
                None
            }
        }).min_by_key(|(g, _, _)| *g) {
            marker_note.push_str(&format!(
                " The next related milestone on your calendar is \"{}\" on {} ({} days after {}).",
                next_milestone.2.title,
                next_milestone.1.format("%b %d, %Y"),
                next_milestone.0,
                start_date.format("%b %d")
            ));
        }
    }

    format!(
        "I found \"{}\"{desc_note} on {start_label}{loc_note}.\n{duration_line}{countdown_note}{marker_note}",
        ev.title
    )
}

fn try_calendar_entity_lookup(
    conn: &Connection,
    lower: &str,
    recent_history: &[AiMessage],
    now: DateTime<Local>,
) -> Result<Option<String>, String> {
    let is_direct_entity_q = [
        "how long is",
        "how long are",
        "when does",
        "when is my",
        "when do ",
        "how many days until",
        "days until",
        "what time is my",
        "what time is the",
        "vacation",
        "holiday",
        "trip",
    ]
    .iter()
    .any(|p| lower.contains(p));

    let explicit_date = extract_explicit_calendar_date(lower, now.date_naive());
    let is_followup_ref = lower.contains("marked on calendar")
        || lower.contains("on calendar")
        || lower.contains("in calendar")
        || (explicit_date.is_some() && lower.split_whitespace().count() <= 5);

    if !is_direct_entity_q && !is_followup_ref {
        return Ok(None);
    }

    let mut keywords = extract_entity_keywords(lower);
    if is_followup_ref || keywords.is_empty() {
        for m in recent_history.iter().rev().take(4) {
            if m.role == "user" {
                for kw in extract_entity_keywords(&m.content) {
                    if !keywords.contains(&kw) {
                        keywords.push(kw);
                    }
                }
            }
        }
    }

    if keywords.is_empty() && explicit_date.is_none() {
        return Ok(None);
    }

    let all_events = repository::list_events(conn)?;
    let mut scored: Vec<(usize, &CalendarEvent)> = all_events
        .iter()
        .filter_map(|ev| {
            let hay = format!("{} {} {}", ev.title, ev.description, ev.location).to_lowercase();
            let kw_hits = keywords.iter().filter(|k| hay.contains(k.as_str())).count();
            let date_hit = match (explicit_date, parse_any_datetime(&ev.start_at)) {
                (Some(tgt), Some((sd, _, _))) if sd == tgt => 1,
                _ => 0,
            };
            let score = kw_hits * 2 + date_hit;
            if kw_hits > 0 || (date_hit > 0 && is_followup_ref) {
                Some((score, ev))
            } else {
                None
            }
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0));

    if scored.is_empty() {
        if is_direct_entity_q {
            return Ok(Some(
                "I searched your NEXUS Calendar (including past and upcoming events) and couldn't find a matching event. Could you check the event title or date?".to_string(),
            ));
        }
        return Ok(None);
    }

    let top_score = scored[0].0;
    let top_matches: Vec<&CalendarEvent> = scored
        .into_iter()
        .filter(|(s, _)| *s == top_score)
        .map(|(_, ev)| ev)
        .collect();

    if top_matches.len() > 1 {
        let mut lines = vec![
            "I found multiple matching calendar events — which one do you mean?".to_string(),
            String::new(),
        ];
        for ev in top_matches.iter().take(6) {
            let date_lbl = parse_any_datetime(&ev.start_at)
                .map(|(d, _, _)| d.format("%b %d, %Y").to_string())
                .unwrap_or_else(|| ev.start_at.clone());
            lines.push(format!("• {} ({date_lbl})", ev.title));
        }
        return Ok(Some(lines.join("\n")));
    }

    Ok(Some(format_event_duration_answer(
        top_matches[0],
        &all_events,
        now,
    )))
}

fn try_fast_greeting(lower: &str) -> Option<String> {
    let clean = lower.trim_matches(|c: char| !c.is_alphanumeric() && !c.is_whitespace());
    if matches!(
        clean,
        "hi" | "hello" | "hey" | "hey nexus" | "hi nexus" | "hello nexus"
    ) {
        return Some("Hey! How can I help you today?".to_string());
    }
    if matches!(
        clean,
        "hi bhai" | "hello bhai" | "hey bhai" | "salam" | "assalamu alaikum" | "namaste"
    ) {
        return Some("Hey bhai! Batao, aaj kya help chahiye?".to_string());
    }
    None
}

fn is_schedule_lookup(lower: &str) -> bool {
    let patterns = [
        "check the schedule",
        "check schedule",
        "check my schedule",
        "show the schedule",
        "show my schedule",
        "my schedule",
        "what's my schedule",
        "whats my schedule",
        "what is my schedule",
        "today's schedule",
        "todays schedule",
        "tomorrow's schedule",
        "tomorrows schedule",
        "check my calendar",
        "check the calendar",
        "show my calendar",
        "upcoming events",
        "upcoming schedule",
        "what do i have today",
        "what do i have tomorrow",
        "what's on my calendar",
        "whats on my calendar",
        "what meetings do i have",
        "any meetings",
        "am i free today",
        "am i free tomorrow",
        "am i free next week",
        "am i free this week",
        "next week schedule",
        "my availability",
        "when am i free",
        "kal kya hai",
        "kal ka schedule",
        "aaj kya hai",
        "aaj ka schedule",
        "schedule dikhao",
        "calendar dikhao",
    ];
    patterns.iter().any(|p| lower.contains(p))
}

fn is_tasks_lookup(lower: &str) -> bool {
    let patterns = [
        "show my pending tasks",
        "show pending tasks",
        "what are my pending tasks",
        "my pending tasks",
        "pending tasks",
        "list my tasks",
        "show my tasks",
        "what tasks do i have",
        "what are my tasks",
        "overdue tasks",
        "what tasks are overdue",
        "check my tasks",
        "tasks dikhao",
        "task dikhao",
        "pending tasks dikhao",
    ];
    patterns.iter().any(|p| lower.contains(p))
}

fn is_projects_lookup(lower: &str) -> bool {
    let patterns = [
        "how is my project going",
        "how are my projects going",
        "project status",
        "projects status",
        "show my projects",
        "my active projects",
        "active projects",
        "check my projects",
        "list my projects",
        "projects dikhao",
        "project dikhao",
    ];
    patterns.iter().any(|p| lower.contains(p))
}

fn parse_event_local_datetime(start_at: &str) -> Option<(NaiveDate, Option<String>)> {
    let s = start_at.trim();
    if s.len() == 10 {
        if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
            return Some((d, None));
        }
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        let local = dt.with_timezone(&Local);
        return Some((local.date_naive(), Some(local.format("%I:%M %p").to_string().trim_start_matches('0').to_string())));
    }
    for fmt in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some((
                ndt.date(),
                Some(ndt.format("%I:%M %p").to_string().trim_start_matches('0').to_string()),
            ));
        }
    }
    if s.len() >= 10 {
        if let Ok(d) = NaiveDate::parse_from_str(&s[..10], "%Y-%m-%d") {
            return Some((d, None));
        }
    }
    None
}

fn parse_due_date(due_at: &str) -> Option<NaiveDate> {
    let s = due_at.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Local).date_naive());
    }
    if s.len() >= 10 {
        return NaiveDate::parse_from_str(&s[..10], "%Y-%m-%d").ok();
    }
    None
}

fn format_event_bullet(ev: &CalendarEvent, time_label: Option<&str>) -> String {
    let when = time_label.unwrap_or("All day");
    let avail_tag = match ev.availability.as_str() {
        "free" => " [Free]",
        "out_of_office" => " [Out of Office]",
        _ => "",
    };
    if ev.location.trim().is_empty() {
        format!("• {when} — {}{avail_tag}", ev.title)
    } else {
        format!("• {when} — {} ({}){avail_tag}", ev.title, ev.location.trim())
    }
}

fn event_inclusive_date_range(ev: &CalendarEvent) -> Option<(NaiveDate, NaiveDate, bool)> {
    let (start_date, _, is_all_day) = parse_any_datetime(&ev.start_at)?;
    let all_day = ev.all_day || is_all_day;
    let end_date = match ev
        .end_at
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .and_then(parse_any_datetime)
    {
        None => start_date,
        Some((raw_end, _, end_all_day)) => {
            if all_day && end_all_day && raw_end > start_date {
                raw_end - Duration::days(1)
            } else if raw_end < start_date {
                start_date
            } else {
                raw_end
            }
        }
    };
    Some((start_date, end_date, all_day))
}

fn format_schedule_reply(
    conn: &Connection,
    lower: &str,
    now: DateTime<Local>,
) -> Result<String, String> {
    let today = now.date_naive();
    let tomorrow = today + Duration::days(1);
    let week_end = today + Duration::days(7);

    let events = repository::list_events(conn)?;
    let asks_next_week = lower.contains("next week") || lower.contains("this week");
    if asks_next_week {
        let range_start = if lower.contains("next week") {
            today + Duration::days(1)
        } else {
            today
        };
        let range_end = range_start + Duration::days(6);
        let mut overlapping: Vec<(NaiveDate, NaiveDate, bool, CalendarEvent)> = Vec::new();
        for ev in events {
            if let Some((s, e, all_day)) = event_inclusive_date_range(&ev) {
                if s <= range_end && e >= range_start {
                    overlapping.push((s, e, all_day, ev));
                }
            }
        }
        overlapping.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.3.title.cmp(&b.3.title)));

        let range_label = format!(
            "{} – {}",
            range_start.format("%b %d"),
            range_end.format("%b %d")
        );
        if overlapping.is_empty() {
            return Ok(format!(
                "You look completely free from {range_label} — no events or duration blocks are scheduled in NEXUS."
            ));
        }

        let mut busy_lines = Vec::new();
        let mut free_lines = Vec::new();
        let mut ooo_lines = Vec::new();
        for (s, e, _all_day, ev) in overlapping {
            let span = if e > s {
                format!("{} – {}", s.format("%b %d"), e.format("%b %d"))
            } else {
                s.format("%b %d").to_string()
            };
            let line = format!("• {} ({span})", ev.title);
            match ev.availability.as_str() {
                "free" => free_lines.push(line),
                "out_of_office" => ooo_lines.push(line),
                _ => busy_lines.push(line),
            }
        }

        let mut out = vec![format!("Here is your availability for {range_label}:")];
        if !ooo_lines.is_empty() {
            out.push(String::new());
            out.push("Out of Office:".into());
            out.extend(ooo_lines);
        }
        if !busy_lines.is_empty() {
            out.push(String::new());
            out.push("Busy:".into());
            out.extend(busy_lines);
        }
        if !free_lines.is_empty() {
            out.push(String::new());
            out.push("Marked Free:".into());
            out.extend(free_lines);
        }
        return Ok(out.join("\n"));
    }

    let mut today_events: Vec<(CalendarEvent, Option<String>, String)> = Vec::new();
    let mut tomorrow_events: Vec<(CalendarEvent, Option<String>, String)> = Vec::new();
    let mut upcoming_events: Vec<(NaiveDate, CalendarEvent, Option<String>, String)> = Vec::new();

    for ev in events {
        if let Some((start_d, end_d, all_day)) = event_inclusive_date_range(&ev) {
            let t = if all_day {
                None
            } else {
                parse_event_local_datetime(&ev.start_at).and_then(|(_, tm)| tm)
            };
            let sort_key = ev.start_at.clone();
            if start_d <= today && end_d >= today {
                today_events.push((ev.clone(), t.clone(), sort_key.clone()));
            }
            if start_d <= tomorrow && end_d >= tomorrow {
                tomorrow_events.push((ev.clone(), t.clone(), sort_key.clone()));
            }
            if start_d > tomorrow && start_d <= week_end {
                upcoming_events.push((start_d, ev, t, sort_key));
            }
        }
    }
    today_events.sort_by(|a, b| a.2.cmp(&b.2));
    tomorrow_events.sort_by(|a, b| a.2.cmp(&b.2));
    upcoming_events.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.3.cmp(&b.3)));

    let asks_tomorrow = lower.contains("tomorrow") || lower.contains("kal ");
    let asks_today = lower.contains("today") || lower.contains("aaj ");

    if asks_tomorrow {
        let tasks = repository::list_tasks(conn)?;
        let tomorrow_tasks: Vec<Task> = tasks
            .into_iter()
            .filter(|t| {
                t.status != "completed"
                    && t.due_at
                        .as_deref()
                        .and_then(parse_due_date)
                        .map(|d| d == tomorrow)
                        .unwrap_or(false)
            })
            .collect();

        let weekday = tomorrow.format("%A");
        if tomorrow_events.is_empty() && tomorrow_tasks.is_empty() {
            return Ok(format!(
                "Tomorrow, {weekday}, your schedule is clear — no events or tasks are due based on your NEXUS data."
            ));
        }
        let mut lines = Vec::new();
        if !tomorrow_events.is_empty() {
            let noun = if tomorrow_events.len() == 1 {
                "1 scheduled event"
            } else {
                "scheduled events"
            };
            if tomorrow_events.len() == 1 {
                lines.push(format!("Tomorrow, {weekday}, you have {noun}:"));
            } else {
                lines.push(format!(
                    "Tomorrow, {weekday}, you have {} {noun}:",
                    tomorrow_events.len()
                ));
            }
            lines.push(String::new());
            for (ev, t, _) in &tomorrow_events {
                lines.push(format_event_bullet(ev, t.as_deref()));
            }
        } else {
            lines.push(format!(
                "Tomorrow, {weekday}, you have no scheduled calendar events."
            ));
        }
        if !tomorrow_tasks.is_empty() {
            lines.push(String::new());
            lines.push(format!("Tasks due tomorrow ({}):", tomorrow_tasks.len()));
            for t in &tomorrow_tasks {
                lines.push(format!("• {} [{}]", t.title, t.priority));
            }
        }
        lines.push(String::new());
        lines.push("Your schedule is otherwise clear based on the events currently synced with NEXUS.".into());
        return Ok(lines.join("\n"));
    }

    if asks_today {
        let weekday = today.format("%A");
        if today_events.is_empty() {
            if !tomorrow_events.is_empty() {
                let mut lines = vec![format!(
                    "Today, {weekday}, you have no scheduled events. Tomorrow ({}) you have:",
                    tomorrow.format("%A")
                )];
                lines.push(String::new());
                for (ev, t, _) in &tomorrow_events {
                    lines.push(format_event_bullet(ev, t.as_deref()));
                }
                return Ok(lines.join("\n"));
            }
            return Ok(format!(
                "Today, {weekday}, your calendar is clear — no events are scheduled in NEXUS."
            ));
        }
        let mut lines = vec![format!("Today, {weekday}, you have {} event(s):", today_events.len()), String::new()];
        for (ev, t, _) in &today_events {
            lines.push(format_event_bullet(ev, t.as_deref()));
        }
        return Ok(lines.join("\n"));
    }

    // General "Check the Schedule"
    if !today_events.is_empty() {
        let mut lines = vec![
            format!("Today, {}, you have {} scheduled event(s):", today.format("%A"), today_events.len()),
            String::new(),
        ];
        for (ev, t, _) in &today_events {
            lines.push(format_event_bullet(ev, t.as_deref()));
        }
        if !tomorrow_events.is_empty() {
            lines.push(String::new());
            lines.push(format!("Tomorrow ({}):", tomorrow.format("%A")));
            for (ev, t, _) in &tomorrow_events {
                lines.push(format_event_bullet(ev, t.as_deref()));
            }
        }
        return Ok(lines.join("\n"));
    }

    if !tomorrow_events.is_empty() {
        let weekday = tomorrow.format("%A");
        let count_phrase = if tomorrow_events.len() == 1 {
            "1 scheduled event".to_string()
        } else {
            format!("{} scheduled events", tomorrow_events.len())
        };
        let mut lines = vec![
            format!("Tomorrow, {weekday}, you have {count_phrase}:"),
            String::new(),
        ];
        for (ev, t, _) in &tomorrow_events {
            lines.push(format_event_bullet(ev, t.as_deref()));
        }
        if !upcoming_events.is_empty() {
            lines.push(String::new());
            lines.push("Later this week:".into());
            for (d, ev, t, _) in upcoming_events.iter().take(5) {
                let day_lbl = d.format("%a %b %-d").to_string();
                let time_lbl = t.as_deref().unwrap_or("All day");
                lines.push(format!("• {day_lbl}, {time_lbl} — {}", ev.title));
            }
        } else {
            lines.push(String::new());
            lines.push("Your schedule is otherwise clear based on the events currently synced with NEXUS.".into());
        }
        return Ok(lines.join("\n"));
    }

    if !upcoming_events.is_empty() {
        let mut lines = vec!["No events are scheduled for today or tomorrow. Upcoming this week:".to_string(), String::new()];
        for (d, ev, t, _) in upcoming_events.iter().take(8) {
            let day_lbl = d.format("%A, %b %d").to_string();
            let time_lbl = t.as_deref().unwrap_or("All day");
            lines.push(format!("• {day_lbl} at {time_lbl} — {}", ev.title));
        }
        return Ok(lines.join("\n"));
    }

    Ok("Your schedule is clear — there are no upcoming events in NEXUS for the next 7 days.".to_string())
}

fn format_tasks_reply(
    conn: &Connection,
    lower: &str,
    now: DateTime<Local>,
) -> Result<String, String> {
    let today = now.date_naive();
    let tasks = repository::list_tasks(conn)?;
    let mut pending: Vec<Task> = tasks
        .into_iter()
        .filter(|t| t.status != "completed")
        .collect();

    if lower.contains("overdue") {
        pending.retain(|t| {
            t.due_at
                .as_deref()
                .and_then(parse_due_date)
                .map(|d| d < today)
                .unwrap_or(false)
        });
        if pending.is_empty() {
            return Ok("You have no overdue tasks right now.".to_string());
        }
    }

    if pending.is_empty() {
        return Ok("You have no pending tasks in NEXUS right now.".to_string());
    }

    pending.sort_by(|a, b| {
        let da = a.due_at.as_deref().and_then(parse_due_date);
        let db = b.due_at.as_deref().and_then(parse_due_date);
        match (da, db) {
            (Some(x), Some(y)) => x.cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.created_at.cmp(&b.created_at),
        }
    });

    let total = pending.len();
    let mut lines = vec![format!("You have {total} pending task(s):"), String::new()];
    for t in pending.iter().take(10) {
        let due_part = match t.due_at.as_deref().and_then(parse_due_date) {
            Some(d) if d < today => format!(" (overdue: {})", d.format("%b %d")),
            Some(d) if d == today => " (due today)".to_string(),
            Some(d) => format!(" (due {})", d.format("%b %d")),
            None => String::new(),
        };
        let proj_part = t
            .project_name
            .as_deref()
            .map(|p| format!(" — {p}"))
            .unwrap_or_default();
        lines.push(format!("• {} [{}]{due_part}{proj_part}", t.title, t.priority));
    }
    if total > 10 {
        lines.push(String::new());
        lines.push(format!("…and {} more in your Tasks workspace.", total - 10));
    }
    Ok(lines.join("\n"))
}

fn format_projects_reply(conn: &Connection) -> Result<String, String> {
    let projects = repository::list_projects(conn)?;
    let active: Vec<_> = projects.into_iter().filter(|p| !p.archived).collect();
    if active.is_empty() {
        return Ok("You don't have any active projects in NEXUS right now.".to_string());
    }
    let mut lines = vec![format!("Here is your project status ({} project(s)):", active.len()), String::new()];
    for p in active.iter().take(8) {
        let deadline = p
            .target_deadline
            .as_deref()
            .filter(|d| !d.trim().is_empty())
            .map(|d| format!(" · deadline {d}"))
            .unwrap_or_default();
        lines.push(format!(
            "• {} ({}) — {}% complete ({}/{} tasks, {}/{} milestones){deadline}",
            p.name,
            p.status,
            p.progress,
            p.completed_tasks,
            p.total_tasks,
            p.completed_milestones,
            p.total_milestones
        ));
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::models::{CreateEventInput, CreateProjectInput, CreateTaskInput};
    use chrono::TimeZone;

    #[test]
    fn deterministic_schedule_tasks_and_projects_queries() {
        let conn = Connection::open_in_memory().unwrap();
        db::init_connection(&conn).unwrap();
        conn.execute("DELETE FROM calendar_events", []).unwrap();
        let now = Local.with_ymd_and_hms(2026, 12, 18, 20, 51, 0).unwrap();

        repository::create_event(
            &conn,
            CreateEventInput {
                title: "Follow up with Mr. Bilal".into(),
                description: None,
                start_at: "2026-12-19T10:00:00+04:00".into(),
                end_at: Some("2026-12-19T11:00:00+04:00".into()),
                location: None,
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
                title: "Submit OS Lab 4".into(),
                description: None,
                category: None,
                priority: Some("high".into()),
                due_at: Some("2026-12-19T17:00:00+04:00".into()),
            },
        )
        .unwrap();

        repository::create_project(
            &conn,
            CreateProjectInput {
                name: "AI Strategy Pilot".into(),
                description: None,
                phase: None,
                status: Some("Active".into()),
                priority: Some("high".into()),
                start_date: None,
                target_deadline: Some("2026-12-30".into()),
                color: None,
            },
        )
        .unwrap();

        let sched = try_deterministic_reply_at(&conn, "Check the Schedule", &[], ResolvedMode::Quick, now)
            .unwrap()
            .expect("should handle Check the Schedule deterministically");
        assert!(sched.contains("Tomorrow, Saturday"));
        assert!(sched.contains("10:00 AM — Follow up with Mr. Bilal"));
        assert!(!sched.contains("Okay, the user"));

        let tmrw = try_deterministic_reply_at(&conn, "What do I have tomorrow?", &[], ResolvedMode::Balanced, now)
            .unwrap()
            .expect("should handle What do I have tomorrow?");
        assert!(tmrw.contains("Follow up with Mr. Bilal"));
        assert!(tmrw.contains("Submit OS Lab 4"));

        let tasks = try_deterministic_reply_at(&conn, "Show my pending tasks", &[], ResolvedMode::Quick, now)
            .unwrap()
            .expect("should handle Show my pending tasks");
        assert!(tasks.contains("Submit OS Lab 4"));

        let proj = try_deterministic_reply_at(&conn, "How is my project going?", &[], ResolvedMode::Balanced, now)
            .unwrap()
            .expect("should handle How is my project going?");
        assert!(proj.contains("AI Strategy Pilot"));

        // Complex strategy query must NOT short-circuit
        let deep = try_deterministic_reply_at(
            &conn,
            "Analyze my active projects and create a two-week execution strategy.",
            &[],
            ResolvedMode::Deep,
            now,
        )
        .unwrap();
        assert!(deep.is_none());
    }

    #[test]
    fn calendar_entity_resolution_duration_followups_no_end_and_disambiguation() {
        let conn = Connection::open_in_memory().unwrap();
        db::init_connection(&conn).unwrap();
        conn.execute("DELETE FROM calendar_events", []).unwrap();
        let now = Local.with_ymd_and_hms(2026, 12, 19, 0, 2, 0).unwrap();

        repository::create_event(
            &conn,
            CreateEventInput {
                title: "Winter Vacation Started".into(),
                description: Some("Starting Of Winter Vacation".into()),
                start_at: "2026-12-18T09:00:00".into(),
                end_at: Some("2026-12-18T23:59:00".into()),
                location: Some("Dubai".into()),
                event_type: Some("reminder".into()),
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            },
        )
        .unwrap();
        repository::create_event(
            &conn,
            CreateEventInput {
                title: "Starting of University".into(),
                description: None,
                start_at: "2027-01-19T09:00:00".into(),
                end_at: Some("2027-01-19T23:59:00".into()),
                location: Some("Dubai".into()),
                event_type: Some("reminder".into()),
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            },
        )
        .unwrap();

        // 1 & 2. Named event lookup + duration + honest note about "Started" & next milestone
        let r1 = try_deterministic_reply_at(&conn, "How long is my Winter vacation?", &[], ResolvedMode::Balanced, now)
            .unwrap()
            .expect("should match Winter Vacation Started");
        assert!(r1.contains("Winter Vacation Started"));
        assert!(r1.contains("14h 59m"));
        assert!(r1.contains("Starting of University"));

        // 3 & 4. Follow-ups: "I marked on Calendar" and "On 18 December"
        let hist = vec![AiMessage {
            id: "u1".into(),
            conversation_id: "c1".into(),
            role: "user".into(),
            content: "How long is my Winter vacation?".into(),
            model: None,
            parent_message_id: None,
            created_at: String::new(),
        }];
        let r3 = try_deterministic_reply_at(&conn, "I marked on Calendar", &hist, ResolvedMode::Balanced, now)
            .unwrap()
            .expect("follow-up should resolve Winter Vacation Started");
        assert!(r3.contains("Winter Vacation Started"));

        let r4 = try_deterministic_reply_at(&conn, "On 18 december", &hist, ResolvedMode::Balanced, now)
            .unwrap()
            .expect("date follow-up should resolve Winter Vacation Started");
        assert!(r4.contains("Winter Vacation Started"));

        // 5. Event with no end date
        repository::create_event(
            &conn,
            CreateEventInput {
                title: "Desert Trip".into(),
                description: None,
                start_at: "2026-12-25T10:00:00".into(),
                end_at: None,
                location: None,
                event_type: Some("meeting".into()),
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            },
        )
        .unwrap();
        let r5 = try_deterministic_reply_at(&conn, "When does my Desert trip end?", &[], ResolvedMode::Quick, now)
            .unwrap()
            .expect("should handle no-end-date event");
        assert!(r5.contains("does not have an end date"));

        // 6. Multiple similar matches -> disambiguation list
        repository::create_event(
            &conn,
            CreateEventInput {
                title: "Summer Holiday A".into(),
                description: None,
                start_at: "2027-07-01".into(),
                end_at: Some("2027-07-05".into()),
                location: None,
                event_type: Some("meeting".into()),
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            },
        )
        .unwrap();
        repository::create_event(
            &conn,
            CreateEventInput {
                title: "Summer Holiday B".into(),
                description: None,
                start_at: "2027-08-01".into(),
                end_at: Some("2027-08-04".into()),
                location: None,
                event_type: Some("meeting".into()),
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            },
        )
        .unwrap();
        let r6 = try_deterministic_reply_at(&conn, "How long is my Summer holiday?", &[], ResolvedMode::Balanced, now)
            .unwrap()
            .expect("should list multiple matching events");
        assert!(r6.contains("multiple matching"));
        assert!(r6.contains("Summer Holiday A"));
        assert!(r6.contains("Summer Holiday B"));
    }

    #[test]
    fn availability_query_distinguishes_busy_free_and_out_of_office_across_duration_events() {
        let conn = Connection::open_in_memory().unwrap();
        db::init_connection(&conn).unwrap();
        conn.execute("DELETE FROM calendar_events", []).unwrap();
        let now = Local.with_ymd_and_hms(2026, 12, 18, 10, 0, 0).unwrap();

        // Exclusive end_at 2026-12-23 => inclusive Dec 20..Dec 22 (3 days)
        repository::create_event(
            &conn,
            CreateEventInput {
                title: "Winter Vacation".into(),
                description: None,
                start_at: "2026-12-20".into(),
                end_at: Some("2026-12-23".into()),
                location: Some("Dubai".into()),
                event_type: Some("vacation".into()),
                event_kind: Some("duration".into()),
                availability: Some("out_of_office".into()),
                all_day: Some(true),
                project_id: None,
            },
        )
        .unwrap();
        repository::create_event(
            &conn,
            CreateEventInput {
                title: "Open Focus Week".into(),
                description: None,
                start_at: "2026-12-23".into(),
                end_at: Some("2026-12-25".into()),
                location: None,
                event_type: Some("availability".into()),
                event_kind: Some("duration".into()),
                availability: Some("free".into()),
                all_day: Some(true),
                project_id: None,
            },
        )
        .unwrap();

        let dur = try_deterministic_reply_at(&conn, "How long is my Winter Vacation?", &[], ResolvedMode::Balanced, now)
            .unwrap()
            .expect("should answer duration");
        assert!(dur.contains("3 days"));
        assert!(dur.contains("Dec 22, 2026"));

        let avail = try_deterministic_reply_at(&conn, "Am I free next week?", &[], ResolvedMode::Balanced, now)
            .unwrap()
            .expect("should answer next week availability");
        assert!(avail.contains("Out of Office:"));
        assert!(avail.contains("Winter Vacation"));
        assert!(avail.contains("Marked Free:"));
        assert!(avail.contains("Open Focus Week"));
    }
}
