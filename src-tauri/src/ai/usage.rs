use chrono::{DateTime, Duration, Local, TimeZone, Timelike, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiUsageEntry {
    pub id: String,
    pub request_id: String,
    pub conversation_id: Option<String>,
    pub attempt_index: i64,
    pub model: String,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
    pub metadata_available: bool,
    pub status: String, // "success" | "failed" | "cancelled" | "empty"
    pub duration_ms: i64,
    pub intelligence_mode: String,
    pub classify_ms: i64,
    pub context_ms: i64,
    pub ttft_ms: Option<i64>,
    pub tool_exec_ms: i64,
    pub retry_count: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct AiUsageMetrics {
    pub intelligence_mode: String,
    pub classify_ms: i64,
    pub context_ms: i64,
    pub ttft_ms: Option<i64>,
    pub tool_exec_ms: i64,
    pub retry_count: i64,
    pub thinking_tokens: Option<i64>,
    pub tool_call_count: i64,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiHourlyBucket {
    pub hour_label: String,
    pub tokens: i64,
    pub requests: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiUsagePeriodStats {
    pub period: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub total_tokens: i64,
    pub successful_requests: i64,
    pub failed_requests: i64,
    pub total_attempts: i64,
    pub avg_tokens_per_request: i64,
    pub untracked_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiUsageSummary {
    pub today: AiUsagePeriodStats,
    pub last24h: AiUsagePeriodStats,
    pub last7d: AiUsagePeriodStats,
    pub hourly24h: Vec<AiHourlyBucket>,
    pub recent_history: Vec<AiUsageEntry>,
}

pub fn record_ai_usage_with_timestamp(
    conn: &Connection,
    request_id: &str,
    conversation_id: Option<&str>,
    attempt_index: i64,
    model: &str,
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    status: &str,
    duration_ms: i64,
    created_at_utc: DateTime<Utc>,
) -> Result<(), String> {
    record_ai_usage_full(
        conn,
        request_id,
        conversation_id,
        attempt_index,
        model,
        input_tokens,
        output_tokens,
        status,
        duration_ms,
        &AiUsageMetrics::default(),
        created_at_utc,
    )
}

pub fn record_ai_usage_full(
    conn: &Connection,
    request_id: &str,
    conversation_id: Option<&str>,
    attempt_index: i64,
    model: &str,
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    status: &str,
    duration_ms: i64,
    metrics: &AiUsageMetrics,
    created_at_utc: DateTime<Utc>,
) -> Result<(), String> {
    let metadata_available = input_tokens.is_some() || output_tokens.is_some();
    let total_tokens = if metadata_available {
        Some(input_tokens.unwrap_or(0).max(0) + output_tokens.unwrap_or(0).max(0))
    } else {
        None
    };

    let normalized_status = match status {
        "success" | "failed" | "cancelled" | "empty" => status,
        _ => "failed",
    };
    let mode_str = if metrics.intelligence_mode.trim().is_empty() {
        "auto"
    } else {
        metrics.intelligence_mode.trim()
    };

    conn.execute(
        "INSERT INTO ai_usage_logs (
            id, request_id, conversation_id, attempt_index, model,
            input_tokens, output_tokens, total_tokens, metadata_available,
            status, duration_ms, intelligence_mode, classify_ms, context_ms,
            ttft_ms, tool_exec_ms, retry_count, thinking_tokens, tool_call_count,
            failure_reason, created_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)",
        params![
            Uuid::new_v4().to_string(),
            request_id,
            conversation_id,
            attempt_index,
            model,
            input_tokens,
            output_tokens,
            total_tokens,
            if metadata_available { 1 } else { 0 },
            normalized_status,
            duration_ms.max(0),
            mode_str,
            metrics.classify_ms.max(0),
            metrics.context_ms.max(0),
            metrics.ttft_ms,
            metrics.tool_exec_ms.max(0),
            metrics.retry_count.max(0),
            metrics.thinking_tokens,
            metrics.tool_call_count.max(0),
            metrics.failure_reason.as_deref(),
            created_at_utc.to_rfc3339()
        ],
    )
    .map_err(|e| format!("Failed to record AI usage: {e}"))?;

    Ok(())
}

pub fn record_ai_usage(
    conn: &Connection,
    request_id: &str,
    conversation_id: Option<&str>,
    attempt_index: i64,
    model: &str,
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    status: &str,
    duration_ms: i64,
) -> Result<(), String> {
    record_ai_usage_with_timestamp(
        conn,
        request_id,
        conversation_id,
        attempt_index,
        model,
        input_tokens,
        output_tokens,
        status,
        duration_ms,
        Utc::now(),
    )
}

fn aggregate_period(
    rows: &[AiUsageEntry],
    period: &str,
    since_utc: DateTime<Utc>,
) -> AiUsagePeriodStats {
    let mut input_tokens = 0_i64;
    let mut output_tokens = 0_i64;
    let mut total_tokens = 0_i64;
    let mut successful_requests = 0_i64;
    let mut failed_requests = 0_i64;
    let mut total_attempts = 0_i64;
    let mut untracked_count = 0_i64;

    for r in rows {
        let Ok(ts) = DateTime::parse_from_rfc3339(&r.created_at) else {
            continue;
        };
        if ts.with_timezone(&Utc) < since_utc {
            continue;
        }
        total_attempts += 1;
        if r.status == "success" {
            successful_requests += 1;
            if r.metadata_available {
                input_tokens += r.input_tokens.unwrap_or(0).max(0);
                output_tokens += r.output_tokens.unwrap_or(0).max(0);
                total_tokens += r.total_tokens.unwrap_or(0).max(0);
            } else {
                untracked_count += 1;
            }
        } else {
            failed_requests += 1;
        }
    }

    let avg_tokens_per_request = if successful_requests > 0 {
        total_tokens / successful_requests
    } else {
        0
    };

    AiUsagePeriodStats {
        period: period.to_string(),
        input_tokens,
        output_tokens,
        total_tokens,
        successful_requests,
        failed_requests,
        total_attempts,
        avg_tokens_per_request,
        untracked_count,
    }
}

pub fn get_ai_usage_summary(
    conn: &Connection,
    now_local: DateTime<Local>,
) -> Result<AiUsageSummary, String> {
    let now_utc = now_local.with_timezone(&Utc);
    let seven_days_ago_utc = now_utc - Duration::days(7);
    let twenty_four_hours_ago_utc = now_utc - Duration::hours(24);

    let midnight_naive = now_local
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .unwrap_or_else(|| now_local.naive_local());
    let today_start_utc = Local
        .from_local_datetime(&midnight_naive)
        .single()
        .or_else(|| Local.from_local_datetime(&midnight_naive).earliest())
        .unwrap_or(now_local)
        .with_timezone(&Utc);

    let mut stmt = conn
        .prepare(
            "SELECT id, request_id, conversation_id, attempt_index, model,
                    input_tokens, output_tokens, total_tokens, metadata_available,
                    status, duration_ms, intelligence_mode, classify_ms, context_ms,
                    ttft_ms, tool_exec_ms, retry_count, created_at
             FROM ai_usage_logs
             WHERE created_at >= ?1
             ORDER BY created_at DESC",
        )
        .map_err(|e| format!("Failed to query ai_usage_logs: {e}"))?;

    let rows: Vec<AiUsageEntry> = stmt
        .query_map(params![seven_days_ago_utc.to_rfc3339()], |row| {
            Ok(AiUsageEntry {
                id: row.get(0)?,
                request_id: row.get(1)?,
                conversation_id: row.get(2)?,
                attempt_index: row.get(3)?,
                model: row.get(4)?,
                input_tokens: row.get(5)?,
                output_tokens: row.get(6)?,
                total_tokens: row.get(7)?,
                metadata_available: row.get::<_, i64>(8)? != 0,
                status: row.get(9)?,
                duration_ms: row.get(10)?,
                intelligence_mode: row.get(11)?,
                classify_ms: row.get(12)?,
                context_ms: row.get(13)?,
                ttft_ms: row.get(14)?,
                tool_exec_ms: row.get(15)?,
                retry_count: row.get(16)?,
                created_at: row.get(17)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let today = aggregate_period(&rows, "today", today_start_utc);
    let last24h = aggregate_period(&rows, "last24h", twenty_four_hours_ago_utc);
    let last7d = aggregate_period(&rows, "last7d", seven_days_ago_utc);

    // Build 24 hourly buckets ending at current local hour
    let current_hour_naive = now_local
        .date_naive()
        .and_hms_opt(now_local.hour(), 0, 0)
        .unwrap_or_else(|| now_local.naive_local());
    let current_hour_local = Local
        .from_local_datetime(&current_hour_naive)
        .single()
        .or_else(|| Local.from_local_datetime(&current_hour_naive).earliest())
        .unwrap_or(now_local);

    let mut hourly24h: Vec<AiHourlyBucket> = Vec::with_capacity(24);
    for offset in (0..24).rev() {
        let bucket_start = current_hour_local - Duration::hours(offset);
        let bucket_end = bucket_start + Duration::hours(1);
        let b_start_utc = bucket_start.with_timezone(&Utc);
        let b_end_utc = bucket_end.with_timezone(&Utc);

        let mut tokens = 0_i64;
        let mut requests = 0_i64;
        for r in &rows {
            if let Ok(ts) = DateTime::parse_from_rfc3339(&r.created_at) {
                let utc = ts.with_timezone(&Utc);
                if utc >= b_start_utc && utc < b_end_utc {
                    requests += 1;
                    if r.status == "success" && r.metadata_available {
                        tokens += r.total_tokens.unwrap_or(0).max(0);
                    }
                }
            }
        }
        hourly24h.push(AiHourlyBucket {
            hour_label: bucket_start.format("%H:00").to_string(),
            tokens,
            requests,
        });
    }

    let recent_history = rows.into_iter().take(25).collect();

    Ok(AiUsageSummary {
        today,
        last24h,
        last7d,
        hourly24h,
        recent_history,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn tracks_today_vs_rolling_24h_retries_and_missing_metadata() {
        let dir = std::env::temp_dir().join(format!("nexus_usage_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("nexus.db");
        let now_local = Local.with_ymd_and_hms(2026, 12, 18, 12, 0, 0).unwrap();
        let now_utc = now_local.with_timezone(&Utc);

        {
            let conn = db::init_database(&db_path).unwrap();

            // 1. Successful normal chat today
            record_ai_usage_with_timestamp(
                &conn,
                "req-1",
                Some("c1"),
                1,
                "qwen3:4b",
                Some(120),
                Some(80),
                "success",
                4200,
                now_utc - Duration::minutes(10),
            )
            .unwrap();

            // 2. Empty attempt + successful retry (same request_id, no double counting)
            record_ai_usage_with_timestamp(
                &conn,
                "req-2",
                Some("c1"),
                1,
                "qwen3:4b",
                None,
                None,
                "empty",
                1200,
                now_utc - Duration::minutes(6),
            )
            .unwrap();
            record_ai_usage_with_timestamp(
                &conn,
                "req-2",
                Some("c1"),
                2,
                "qwen3:4b",
                Some(200),
                Some(100),
                "success",
                3100,
                now_utc - Duration::minutes(5),
            )
            .unwrap();

            // 3. Cancelled attempt
            record_ai_usage_with_timestamp(
                &conn,
                "req-3",
                Some("c1"),
                1,
                "qwen3:4b",
                None,
                None,
                "cancelled",
                500,
                now_utc - Duration::minutes(3),
            )
            .unwrap();

            // 4. Success with unavailable metadata (must NOT invent tokens)
            record_ai_usage_with_timestamp(
                &conn,
                "req-4",
                Some("c1"),
                1,
                "qwen3:4b",
                None,
                None,
                "success",
                1800,
                now_utc - Duration::minutes(1),
            )
            .unwrap();
        }

        // Reopen DB to verify persistence across app restart
        let conn = db::init_database(&db_path).unwrap();
        let summary = get_ai_usage_summary(&conn, now_local).unwrap();

        assert_eq!(summary.today.input_tokens, 320);
        assert_eq!(summary.today.output_tokens, 180);
        assert_eq!(summary.today.total_tokens, 500);
        assert_eq!(summary.today.successful_requests, 3);
        assert_eq!(summary.today.failed_requests, 2);
        assert_eq!(summary.today.total_attempts, 5);
        assert_eq!(summary.today.untracked_count, 1);
        assert_eq!(summary.hourly24h.len(), 24);
        assert_eq!(summary.recent_history.len(), 5);

        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn distinguishes_today_from_rolling_24h_across_midnight() {
        let conn = Connection::open_in_memory().unwrap();
        db::run_migrations(&conn).unwrap();

        // Simulate 2:00 AM local time: 5 hours ago was yesterday 9:00 PM (inside 24h, outside Today)
        let now_local = Local
            .with_ymd_and_hms(2026, 12, 18, 2, 0, 0)
            .unwrap();
        let yesterday_evening_utc = (now_local - Duration::hours(5)).with_timezone(&Utc);
        let this_morning_utc = (now_local - Duration::minutes(30)).with_timezone(&Utc);

        record_ai_usage_with_timestamp(
            &conn,
            "req-y",
            None,
            1,
            "qwen3:4b",
            Some(400),
            Some(100),
            "success",
            2000,
            yesterday_evening_utc,
        )
        .unwrap();
        record_ai_usage_with_timestamp(
            &conn,
            "req-t",
            None,
            1,
            "qwen3:4b",
            Some(150),
            Some(50),
            "success",
            1500,
            this_morning_utc,
        )
        .unwrap();

        let summary = get_ai_usage_summary(&conn, now_local).unwrap();
        assert_eq!(summary.today.total_tokens, 200);
        assert_eq!(summary.last24h.total_tokens, 700);
        assert_eq!(summary.last7d.total_tokens, 700);
    }
}
