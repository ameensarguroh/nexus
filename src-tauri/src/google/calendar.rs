use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::Duration;
use uuid::Uuid;

use crate::db::DbState;
use crate::google::GoogleAuthState;
use crate::google::oauth::{get_auth_status, get_valid_access_token};

const CALENDAR_API_BASE: &str = "https://www.googleapis.com/calendar/v3";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleCalendarInfo {
    pub id: String,
    pub summary: String,
    pub primary: bool,
    pub time_zone: Option<String>,
    pub access_role: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSyncStatus {
    pub selected_calendar_id: Option<String>,
    pub selected_calendar_name: Option<String>,
    pub status: String, // "idle" | "syncing" | "error"
    pub last_synced_at: Option<String>,
    pub last_error: Option<String>,
    pub pending_push_count: i64,
    pub conflict_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSyncSummary {
    pub pulled_count: usize,
    pub pushed_count: usize,
    pub deleted_count: usize,
    pub conflict_count: usize,
    pub full_resync: bool,
    pub status: CalendarSyncStatus,
}

#[derive(Debug, Deserialize)]
struct GoogleCalendarListResponse {
    items: Option<Vec<GoogleCalendarListItem>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleCalendarListItem {
    id: String,
    summary: Option<String>,
    primary: Option<bool>,
    time_zone: Option<String>,
    access_role: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleEventsListResponse {
    pub items: Option<Vec<GoogleRemoteEvent>>,
    pub next_page_token: Option<String>,
    pub next_sync_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleEventDateTime {
    pub date: Option<String>,
    pub date_time: Option<String>,
    pub time_zone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleRemoteEvent {
    pub id: String,
    pub status: Option<String>,
    pub etag: Option<String>,
    pub updated: Option<String>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start: Option<GoogleEventDateTime>,
    pub end: Option<GoogleEventDateTime>,
    pub recurrence: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
struct LocalEventRow {
    id: String,
    title: String,
    description: String,
    start_at: String,
    end_at: Option<String>,
    location: String,
    all_day: bool,
    timezone: Option<String>,
    recurrence_rule: Option<String>,
    external_id: Option<String>,
    etag: Option<String>,
    sync_state: String,
    deleted_at: Option<String>,
    availability: String,
}

fn build_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))
}

// ============================================================================
// CALENDAR LIST & SELECTION
// ============================================================================

pub async fn list_google_calendars(
    google_state: &GoogleAuthState,
) -> Result<Vec<GoogleCalendarInfo>, String> {
    let token = get_valid_access_token(google_state).await?;
    let http = build_http_client()?;

    let resp = http
        .get(format!("{CALENDAR_API_BASE}/users/me/calendarList"))
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|e| format!("Failed to reach Google Calendar API: {e}"))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Google Calendar API error ({code}): {body}"));
    }

    let parsed: GoogleCalendarListResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid Google Calendar list response: {e}"))?;

    let mut list: Vec<GoogleCalendarInfo> = parsed
        .items
        .unwrap_or_default()
        .into_iter()
        .map(|item| GoogleCalendarInfo {
            id: item.id,
            summary: item.summary.unwrap_or_else(|| "Untitled Calendar".into()),
            primary: item.primary.unwrap_or(false),
            time_zone: item.time_zone,
            access_role: item.access_role,
        })
        .collect();

    list.sort_by(|a, b| b.primary.cmp(&a.primary).then(a.summary.cmp(&b.summary)));
    Ok(list)
}

pub fn select_google_calendar(
    conn: &Connection,
    calendar_id: &str,
    calendar_name: &str,
    account_email: Option<&str>,
) -> Result<CalendarSyncStatus, String> {
    let cal_id = calendar_id.trim();
    if cal_id.is_empty() {
        return Err("Calendar ID cannot be empty".into());
    }
    let cal_name = calendar_name.trim();
    let now = Utc::now().to_rfc3339();

    // If changing calendars, reset sync_token so the newly selected calendar does a clean initial pull
    let prev_cal: Option<String> = conn
        .query_row(
            "SELECT selected_container_id FROM sync_cursors WHERE provider = 'google_calendar'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed to inspect sync cursor: {e}"))?
        .flatten();

    let changed = prev_cal.as_deref() != Some(cal_id);

    conn.execute(
        "
        INSERT INTO sync_cursors (provider, account_email, sync_token, status, selected_container_id, selected_container_name, updated_at)
        VALUES ('google_calendar', ?1, NULL, 'idle', ?2, ?3, ?4)
        ON CONFLICT(provider) DO UPDATE SET
            account_email = COALESCE(?1, sync_cursors.account_email),
            sync_token = CASE WHEN ?5 THEN NULL ELSE sync_cursors.sync_token END,
            selected_container_id = ?2,
            selected_container_name = ?3,
            last_error = NULL,
            updated_at = ?4
        ",
        params![account_email, cal_id, cal_name, now, changed],
    )
    .map_err(|e| format!("Failed to save selected Google Calendar: {e}"))?;

    get_calendar_sync_status(conn)
}

pub fn get_calendar_sync_status(conn: &Connection) -> Result<CalendarSyncStatus, String> {
    let cursor: Option<(Option<String>, Option<String>, String, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT selected_container_id, selected_container_name, status, last_synced_at, last_error FROM sync_cursors WHERE provider = 'google_calendar'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .map_err(|e| format!("Failed to query calendar sync status: {e}"))?;

    let pending_push_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM calendar_events WHERE sync_state IN ('pending_push', 'pending_delete') OR (external_id IS NULL AND deleted_at IS NULL)",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let conflict_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sync_conflicts WHERE entity_type = 'event' AND resolved_at IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    Ok(match cursor {
        Some((selected_calendar_id, selected_calendar_name, status, last_synced_at, last_error)) => {
            CalendarSyncStatus {
                selected_calendar_id,
                selected_calendar_name,
                status,
                last_synced_at,
                last_error,
                pending_push_count,
                conflict_count,
            }
        }
        None => CalendarSyncStatus {
            selected_calendar_id: None,
            selected_calendar_name: None,
            status: "idle".into(),
            last_synced_at: None,
            last_error: None,
            pending_push_count,
            conflict_count,
        },
    })
}

// ============================================================================
// PURE RECONCILIATION ENGINE (TESTABLE WITHOUT NETWORK)
// ============================================================================

fn parse_google_event_times(
    remote: &GoogleRemoteEvent,
) -> Option<(String, Option<String>, bool, Option<String>)> {
    let start = remote.start.as_ref()?;
    if let Some(ref date_only) = start.date {
        let end_date = remote.end.as_ref().and_then(|e| e.date.clone());
        return Some((date_only.clone(), end_date, true, start.time_zone.clone()));
    }
    if let Some(ref dt) = start.date_time {
        let end_dt = remote.end.as_ref().and_then(|e| e.date_time.clone());
        return Some((dt.clone(), end_dt, false, start.time_zone.clone()));
    }
    None
}

pub fn reconcile_remote_events(
    conn: &Connection,
    calendar_id: &str,
    items: &[GoogleRemoteEvent],
) -> Result<(usize, usize), String> {
    let mut pulled_count = 0usize;
    let mut conflict_count = 0usize;
    let now = Utc::now().to_rfc3339();

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin reconcile transaction: {e}"))?;

    for remote in items {
        let existing: Option<LocalEventRow> = tx
            .query_row(
                "SELECT id, title, description, start_at, end_at, location, all_day, timezone, recurrence_rule, external_id, etag, sync_state, deleted_at, availability FROM calendar_events WHERE external_calendar_id = ?1 AND external_id = ?2",
                params![calendar_id, remote.id],
                |r| {
                    let all_day_int: i64 = r.get(6)?;
                    Ok(LocalEventRow {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        description: r.get(2)?,
                        start_at: r.get(3)?,
                        end_at: r.get(4)?,
                        location: r.get(5)?,
                        all_day: all_day_int != 0,
                        timezone: r.get(7)?,
                        recurrence_rule: r.get(8)?,
                        external_id: r.get(9)?,
                        etag: r.get(10)?,
                        sync_state: r.get(11)?,
                        deleted_at: r.get(12)?,
                        availability: r.get::<_, String>(13).unwrap_or_else(|_| "busy".into()),
                    })
                },
            )
            .optional()
            .map_err(|e| format!("Failed to lookup synced event: {e}"))?;

        let is_cancelled = remote.status.as_deref() == Some("cancelled");

        if is_cancelled {
            if let Some(local) = existing {
                if local.sync_state == "pending_push" {
                    // Concurrent local edit + remote deletion -> conflict
                    let local_snap = json!({
                        "title": local.title,
                        "startAt": local.start_at,
                        "endAt": local.end_at,
                        "location": local.location,
                        "description": local.description,
                    });
                    let remote_snap = serde_json::to_string(remote).unwrap_or_default();
                    tx.execute(
                        "INSERT INTO sync_conflicts (id, entity_type, local_id, remote_id, local_snapshot_json, remote_snapshot_json, detected_at) VALUES (?1, 'event', ?2, ?3, ?4, ?5, ?6)",
                        params![format!("conf-{}", Uuid::new_v4()), local.id, remote.id, local_snap.to_string(), remote_snap, now],
                    )
                    .map_err(|e| format!("Failed to record conflict: {e}"))?;
                    tx.execute(
                        "UPDATE calendar_events SET sync_state = 'conflict', updated_at = ?1 WHERE id = ?2",
                        params![now, local.id],
                    )
                    .map_err(|e| format!("Failed to mark event conflict: {e}"))?;
                    conflict_count += 1;
                } else if local.deleted_at.is_none() {
                    tx.execute(
                        "UPDATE calendar_events SET deleted_at = ?1, sync_state = 'synced', etag = ?2, updated_at = ?1 WHERE id = ?3",
                        params![now, remote.etag, local.id],
                    )
                    .map_err(|e| format!("Failed to tombstone remotely deleted event: {e}"))?;
                    pulled_count += 1;
                }
            }
            continue;
        }

        let Some((start_at, end_at, all_day, timezone)) = parse_google_event_times(remote) else {
            continue;
        };

        let title = remote
            .summary
            .clone()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "(No title)".into());
        let description = remote.description.clone().unwrap_or_default();
        let location = remote.location.clone().unwrap_or_default();
        let recurrence_rule = remote
            .recurrence
            .as_ref()
            .and_then(|v| v.first().cloned());

        match existing {
            None => {
                let id = format!("evt-{}", Uuid::new_v4());
                tx.execute(
                    "INSERT INTO calendar_events (id, title, description, start_at, end_at, location, event_type, project_id, external_id, external_calendar_id, etag, remote_updated_at, all_day, timezone, recurrence_rule, sync_state, deleted_at, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'meeting', NULL, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'synced', NULL, ?14, ?14)",
                    params![
                        id,
                        title,
                        description,
                        start_at,
                        end_at,
                        location,
                        remote.id,
                        calendar_id,
                        remote.etag,
                        remote.updated,
                        if all_day { 1 } else { 0 },
                        timezone,
                        recurrence_rule,
                        now
                    ],
                )
                .map_err(|e| format!("Failed to insert pulled Google event: {e}"))?;
                pulled_count += 1;
            }
            Some(local) => {
                let remote_changed = remote.etag.is_some() && remote.etag != local.etag;
                if (local.sync_state == "pending_push" || local.sync_state == "pending_delete")
                    && remote_changed
                {
                    let local_snap = json!({
                        "title": local.title,
                        "startAt": local.start_at,
                        "endAt": local.end_at,
                        "location": local.location,
                        "description": local.description,
                    });
                    let remote_snap = serde_json::to_string(remote).unwrap_or_default();
                    tx.execute(
                        "INSERT INTO sync_conflicts (id, entity_type, local_id, remote_id, local_snapshot_json, remote_snapshot_json, detected_at) VALUES (?1, 'event', ?2, ?3, ?4, ?5, ?6)",
                        params![format!("conf-{}", Uuid::new_v4()), local.id, remote.id, local_snap.to_string(), remote_snap, now],
                    )
                    .map_err(|e| format!("Failed to record event conflict: {e}"))?;
                    tx.execute(
                        "UPDATE calendar_events SET sync_state = 'conflict', updated_at = ?1 WHERE id = ?2",
                        params![now, local.id],
                    )
                    .map_err(|e| format!("Failed to mark event conflict: {e}"))?;
                    conflict_count += 1;
                } else if local.sync_state == "synced" {
                    // Preserve local project_id and event_type; update synced fields
                    tx.execute(
                        "UPDATE calendar_events SET title = ?1, description = ?2, start_at = ?3, end_at = ?4, location = ?5, all_day = ?6, timezone = ?7, recurrence_rule = ?8, etag = ?9, remote_updated_at = ?10, deleted_at = NULL, updated_at = ?11 WHERE id = ?12",
                        params![
                            title,
                            description,
                            start_at,
                            end_at,
                            location,
                            if all_day { 1 } else { 0 },
                            timezone,
                            recurrence_rule,
                            remote.etag,
                            remote.updated,
                            now,
                            local.id
                        ],
                    )
                    .map_err(|e| format!("Failed to update synced Google event: {e}"))?;
                    pulled_count += 1;
                }
            }
        }
    }

    tx.commit()
        .map_err(|e| format!("Failed to commit reconciled events: {e}"))?;
    Ok((pulled_count, conflict_count))
}

pub fn build_google_event_payload(local: &LocalEventRow) -> Value {
    let mut body = json!({
        "summary": local.title,
        "description": local.description,
        "location": local.location,
    });

    if local.all_day || !local.start_at.contains('T') {
        let start_date = local.start_at.chars().take(10).collect::<String>();
        let mut end_date = local
            .end_at
            .as_deref()
            .map(|e| e.chars().take(10).collect::<String>())
            .unwrap_or_else(|| start_date.clone());
        // Google Calendar API requires exclusive end.date strictly greater than start.date
        if end_date <= start_date {
            if let Ok(sd) = chrono::NaiveDate::parse_from_str(&start_date, "%Y-%m-%d") {
                end_date = (sd + chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
            }
        }
        body["start"] = json!({ "date": start_date });
        body["end"] = json!({ "date": end_date });
    } else {
        let tz = local.timezone.as_deref().unwrap_or("UTC");
        let start_dt = if local.start_at.ends_with('Z') || local.start_at.contains('+') {
            local.start_at.clone()
        } else {
            format!("{}Z", local.start_at)
        };
        let end_dt = local
            .end_at
            .as_deref()
            .map(|e| {
                if e.ends_with('Z') || e.contains('+') {
                    e.to_string()
                } else {
                    format!("{e}Z")
                }
            })
            .unwrap_or_else(|| start_dt.clone());
        body["start"] = json!({ "dateTime": start_dt, "timeZone": tz });
        body["end"] = json!({ "dateTime": end_dt, "timeZone": tz });
    }

    if let Some(ref rrule) = local.recurrence_rule {
        if !rrule.trim().is_empty() {
            body["recurrence"] = json!([rrule]);
        }
    }

    body["transparency"] = if local.availability == "free" {
        json!("transparent")
    } else {
        json!("opaque")
    };

    body
}

// ============================================================================
// FULL TWO-WAY SYNC ORCHESTRATOR
// ============================================================================

pub async fn sync_google_calendar(
    db_state: &DbState,
    google_state: &GoogleAuthState,
) -> Result<CalendarSyncSummary, String> {
    let auth_status = get_auth_status(google_state);
    if !auth_status.connected {
        return Err("Connect your Google account in Settings before syncing.".into());
    }

    let (calendar_id, existing_sync_token) = {
        let conn = db_state
            .0
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let row: Option<(Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT selected_container_id, sync_token FROM sync_cursors WHERE provider = 'google_calendar'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| format!("Failed to read calendar sync cursor: {e}"))?;

        let cal_id = row
            .as_ref()
            .and_then(|r| r.0.clone())
            .ok_or_else(|| "Select a Google Calendar in Settings before syncing.".to_string())?;
        let sync_tok = row.and_then(|r| r.1);

        conn.execute(
            "UPDATE sync_cursors SET status = 'syncing', last_error = NULL, updated_at = ?1 WHERE provider = 'google_calendar'",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to mark sync_cursors syncing: {e}"))?;

        (cal_id, sync_tok)
    };

    let result = run_calendar_sync_inner(
        &db_state.0,
        google_state,
        &calendar_id,
        existing_sync_token,
    )
    .await;

    match result {
        Ok(summary) => Ok(summary),
        Err(err_msg) => {
            if let Ok(conn) = db_state.0.lock() {
                let _ = conn.execute(
                    "UPDATE sync_cursors SET status = 'error', last_error = ?1, updated_at = ?2 WHERE provider = 'google_calendar'",
                    params![err_msg, Utc::now().to_rfc3339()],
                );
            }
            Err(err_msg)
        }
    }
}

async fn run_calendar_sync_inner(
    db_mutex: &Mutex<Connection>,
    google_state: &GoogleAuthState,
    calendar_id: &str,
    existing_sync_token: Option<String>,
) -> Result<CalendarSyncSummary, String> {
    let token = get_valid_access_token(google_state).await?;
    let http = build_http_client()?;
    let encoded_cal = url::form_urlencoded::byte_serialize(calendar_id.as_bytes()).collect::<String>();

    // Step 1: Pull from Google (with 410 Gone automatic full-resync fallback)
    let mut full_resync = existing_sync_token.is_none();
    let mut sync_token_to_use = existing_sync_token;
    let mut all_remote_items: Vec<GoogleRemoteEvent> = Vec::new();
    let mut new_sync_token: Option<String> = None;

    'resync: loop {
        all_remote_items.clear();
        let mut page_token: Option<String> = None;

        loop {
            let mut req_url = url::Url::parse(&format!(
                "{CALENDAR_API_BASE}/calendars/{encoded_cal}/events"
            ))
            .map_err(|e| format!("Invalid calendar events URL: {e}"))?;

            {
                let mut qp = req_url.query_pairs_mut();
                qp.append_pair("maxResults", "250");
                qp.append_pair("singleEvents", "false");
                if let Some(ref st) = sync_token_to_use {
                    qp.append_pair("syncToken", st);
                } else {
                    qp.append_pair("showDeleted", "true");
                }
                if let Some(ref pt) = page_token {
                    qp.append_pair("pageToken", pt);
                }
            }

            let resp = http
                .get(req_url)
                .bearer_auth(&token)
                .send()
                .await
                .map_err(|e| format!("Failed to reach Google Calendar API: {e}"))?;

            if resp.status().as_u16() == 410 && sync_token_to_use.is_some() {
                // Expired/invalid syncToken -> clear and perform safe full resync
                sync_token_to_use = None;
                full_resync = true;
                continue 'resync;
            }

            if !resp.status().is_success() {
                let code = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(format!("Google Calendar pull failed ({code}): {body}"));
            }

            let parsed: GoogleEventsListResponse = resp
                .json()
                .await
                .map_err(|e| format!("Invalid Google Calendar events JSON: {e}"))?;

            if let Some(items) = parsed.items {
                all_remote_items.extend(items);
            }

            if let Some(next_page) = parsed.next_page_token {
                page_token = Some(next_page);
            } else {
                new_sync_token = parsed.next_sync_token;
                break 'resync;
            }
        }
    }

    // Reconcile pulled items in SQLite
    let (pulled_count, conflict_count) = {
        let conn = db_mutex
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        reconcile_remote_events(&conn, calendar_id, &all_remote_items)?
    };

    // Step 2: Gather local pending pushes & deletes
    let (to_delete, to_push) = {
        let conn = db_mutex
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, description, start_at, end_at, location, all_day, timezone, recurrence_rule, external_id, etag, sync_state, deleted_at, availability FROM calendar_events WHERE sync_state IN ('pending_push', 'pending_delete', 'local_only')",
            )
            .map_err(|e| format!("Failed to query pending local events: {e}"))?;

        let rows = stmt
            .query_map([], |r| {
                let all_day_int: i64 = r.get(6)?;
                Ok(LocalEventRow {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    description: r.get(2)?,
                    start_at: r.get(3)?,
                    end_at: r.get(4)?,
                    location: r.get(5)?,
                    all_day: all_day_int != 0,
                    timezone: r.get(7)?,
                    recurrence_rule: r.get(8)?,
                    external_id: r.get(9)?,
                    etag: r.get(10)?,
                    sync_state: r.get(11)?,
                    deleted_at: r.get(12)?,
                    availability: r.get::<_, String>(13).unwrap_or_else(|_| "busy".into()),
                })
            })
            .map_err(|e| format!("Failed to map pending local events: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Failed to read pending local events: {e}"))?;

        let mut del = Vec::new();
        let mut push = Vec::new();
        for row in rows {
            if row.sync_state == "pending_delete" || row.deleted_at.is_some() {
                if row.external_id.is_some() {
                    del.push(row);
                }
            } else {
                push.push(row);
            }
        }
        (del, push)
    };

    let mut pushed_count = 0usize;
    let mut deleted_count = 0usize;

    // Step 3: Push deletes to Google
    for row in to_delete {
        if let Some(ref ext_id) = row.external_id {
            let enc_evt = url::form_urlencoded::byte_serialize(ext_id.as_bytes()).collect::<String>();
            let resp = http
                .delete(format!("{CALENDAR_API_BASE}/calendars/{encoded_cal}/events/{enc_evt}"))
                .bearer_auth(&token)
                .send()
                .await
                .map_err(|e| format!("Failed to delete event on Google: {e}"))?;

            let code = resp.status().as_u16();
            if resp.status().is_success() || code == 404 || code == 410 {
                let conn = db_mutex
                    .lock()
                    .map_err(|_| "Database lock poisoned".to_string())?;
                conn.execute(
                    "UPDATE calendar_events SET sync_state = 'synced', updated_at = ?1 WHERE id = ?2",
                    params![Utc::now().to_rfc3339(), row.id],
                )
                .map_err(|e| format!("Failed to finalize deleted event state: {e}"))?;
                deleted_count += 1;
            } else {
                let body = resp.text().await.unwrap_or_default();
                return Err(format!("Google Calendar delete failed ({code}): {body}"));
            }
        }
    }

    // Step 4: Push creates & updates to Google
    for row in to_push {
        let payload = build_google_event_payload(&row);
        let resp = if let Some(ref ext_id) = row.external_id {
            let enc_evt = url::form_urlencoded::byte_serialize(ext_id.as_bytes()).collect::<String>();
            http.patch(format!("{CALENDAR_API_BASE}/calendars/{encoded_cal}/events/{enc_evt}"))
                .bearer_auth(&token)
                .json(&payload)
                .send()
                .await
        } else {
            http.post(format!("{CALENDAR_API_BASE}/calendars/{encoded_cal}/events"))
                .bearer_auth(&token)
                .json(&payload)
                .send()
                .await
        }
        .map_err(|e| format!("Failed to push event to Google: {e}"))?;

        if !resp.status().is_success() {
            let code = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Google Calendar push failed ({code}): {body}"));
        }

        let remote_saved: GoogleRemoteEvent = resp
            .json()
            .await
            .map_err(|e| format!("Invalid Google Calendar push response: {e}"))?;

        let conn = db_mutex
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "UPDATE calendar_events SET external_id = ?1, external_calendar_id = ?2, etag = ?3, remote_updated_at = ?4, sync_state = 'synced', updated_at = ?5 WHERE id = ?6",
            params![
                remote_saved.id,
                calendar_id,
                remote_saved.etag,
                remote_saved.updated,
                Utc::now().to_rfc3339(),
                row.id
            ],
        )
        .map_err(|e| format!("Failed to update pushed event metadata: {e}"))?;
        pushed_count += 1;
    }

    // Step 5: Persist new syncToken & idle status
    let status = {
        let conn = db_mutex
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE sync_cursors SET sync_token = COALESCE(?1, sync_token), last_synced_at = ?2, last_error = NULL, status = 'idle', updated_at = ?2 WHERE provider = 'google_calendar'",
            params![new_sync_token, now],
        )
        .map_err(|e| format!("Failed to update calendar sync cursor: {e}"))?;

        let _ = conn.execute(
            "INSERT INTO activity_log (id, action, entity_type, entity_title, created_at) VALUES (?1, 'Synced', 'google_calendar', ?2, ?3)",
            params![
                format!("act-{}", Uuid::new_v4()),
                format!("{pulled_count} pulled, {pushed_count} pushed"),
                now
            ],
        );

        get_calendar_sync_status(&conn)?
    };

    Ok(CalendarSyncSummary {
        pulled_count,
        pushed_count,
        deleted_count,
        conflict_count,
        full_resync,
        status,
    })
}
