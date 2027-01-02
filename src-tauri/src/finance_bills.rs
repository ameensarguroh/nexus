use chrono::{Datelike, Duration, Local, NaiveDate, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::finance::{
    CreateTransactionInput, create_transaction, normalize_currency, normalize_entity,
};

// ============================================================================
// MODELS
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringExpenseRule {
    pub id: String,
    pub name: String,
    pub amount: f64,
    pub currency: String,
    pub category: String,
    pub entity: String,
    pub frequency: String, // weekly | monthly | bimonthly | quarterly | half_yearly | yearly | custom
    pub custom_interval_days: Option<i64>,
    pub due_day: i64,
    pub start_date: String,
    pub end_date: Option<String>,
    pub account_id: Option<String>,
    pub account_name: Option<String>,
    pub status: String, // active | paused
    pub reminder_days_before: i64,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRecurringRuleInput {
    pub name: String,
    pub amount: f64,
    pub currency: Option<String>,
    pub category: Option<String>,
    pub entity: Option<String>,
    pub frequency: Option<String>,
    pub custom_interval_days: Option<i64>,
    pub due_day: Option<i64>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub account_id: Option<String>,
    pub reminder_days_before: Option<i64>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRecurringRuleInput {
    pub id: String,
    pub name: Option<String>,
    pub amount: Option<f64>,
    pub currency: Option<String>,
    pub category: Option<String>,
    pub entity: Option<String>,
    pub frequency: Option<String>,
    pub custom_interval_days: Option<i64>,
    pub due_day: Option<i64>,
    pub start_date: Option<String>,
    pub end_date: Option<Option<String>>,
    pub account_id: Option<Option<String>>,
    pub status: Option<String>,
    pub reminder_days_before: Option<i64>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BillOccurrence {
    pub id: String,
    pub rule_id: Option<String>,
    pub name: String,
    pub amount: f64,
    pub currency: String,
    pub category: String,
    pub entity: String,
    pub due_date: String,
    pub frequency: String,
    pub status: String,         // "unpaid" | "paid"
    pub display_status: String, // "paid" | "due_today" | "overdue" | "upcoming"
    pub paid_date: Option<String>,
    pub paid_account_id: Option<String>,
    pub paid_account_name: Option<String>,
    pub linked_tx_id: Option<String>,
    pub exchange_rate_at_payment: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkBillPaidInput {
    pub bill_id: String,
    pub paid_date: Option<String>,
    pub account_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeRateInfo {
    pub pair: String,
    pub rate: Option<f64>,         // 1 AED = X INR
    pub inverse_rate: Option<f64>, // 1 INR = Y AED
    pub provider: String,
    pub fetched_at: Option<String>,
    pub status: String, // "live" | "cached" | "unavailable"
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FxSettings {
    pub base_currency: String,
    pub secondary_currency: String,
    pub display_currency: String,
    pub api_url: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BillsDashboard {
    pub due_today: Vec<BillOccurrence>,
    pub upcoming: Vec<BillOccurrence>,
    pub paid_this_month: Vec<BillOccurrence>,
    pub overdue: Vec<BillOccurrence>,
    pub all_bills: Vec<BillOccurrence>,
    pub rules: Vec<RecurringExpenseRule>,
    pub next_payment_due: Option<BillOccurrence>,
    pub monthly_recurring_aed: f64,
    pub monthly_recurring_inr: f64,
    pub paid_this_month_aed: f64,
    pub paid_this_month_inr: f64,
    pub upcoming_total_aed: f64,
    pub upcoming_total_inr: f64,
    pub overdue_count: usize,
    pub exchange_rate: ExchangeRateInfo,
    pub fx_settings: FxSettings,
}

// ============================================================================
// HELPERS
// ============================================================================

fn round2(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}

fn normalize_frequency(raw: Option<&str>) -> String {
    match raw.unwrap_or("monthly").trim().to_lowercase().as_str() {
        "weekly" => "weekly",
        "bimonthly" | "every_2_months" | "2months" => "bimonthly",
        "quarterly" => "quarterly",
        "half_yearly" | "halfyearly" | "6months" => "half_yearly",
        "yearly" | "annual" => "yearly",
        "custom" => "custom",
        _ => "monthly",
    }
    .to_string()
}

fn add_months_clamped(date: NaiveDate, months: i32, preferred_day: u32) -> NaiveDate {
    let total_months = date.year() * 12 + (date.month() as i32 - 1) + months;
    let new_year = total_months.div_euclid(12);
    let new_month = (total_months.rem_euclid(12) + 1) as u32;
    let last_day = last_day_of_month(new_year, new_month);
    let day = preferred_day.min(last_day).max(1);
    NaiveDate::from_ymd_opt(new_year, new_month, day).unwrap_or(date)
}

fn last_day_of_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(ny, nm, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(28)
}

fn advance_due_date(
    current: NaiveDate,
    frequency: &str,
    due_day: u32,
    custom_days: Option<i64>,
) -> NaiveDate {
    match frequency {
        "weekly" => current + Duration::days(7),
        "monthly" => add_months_clamped(current, 1, due_day),
        "bimonthly" => add_months_clamped(current, 2, due_day),
        "quarterly" => add_months_clamped(current, 3, due_day),
        "half_yearly" => add_months_clamped(current, 6, due_day),
        "yearly" => add_months_clamped(current, 12, due_day),
        "custom" => current + Duration::days(custom_days.unwrap_or(30).max(1)),
        _ => add_months_clamped(current, 1, due_day),
    }
}

fn monthly_equivalent(amount: f64, frequency: &str, custom_days: Option<i64>) -> f64 {
    match frequency {
        "weekly" => amount * (52.0 / 12.0),
        "monthly" => amount,
        "bimonthly" => amount / 2.0,
        "quarterly" => amount / 3.0,
        "half_yearly" => amount / 6.0,
        "yearly" => amount / 12.0,
        "custom" => {
            let days = custom_days.unwrap_or(30).max(1) as f64;
            amount * (30.0 / days)
        }
        _ => amount,
    }
}

// ============================================================================
// EXCHANGE RATE (LIVE API + SQLITE CACHE — NEVER FABRICATES)
// ============================================================================

pub fn get_fx_settings(conn: &Connection) -> FxSettings {
    conn.query_row(
        "SELECT base_currency, secondary_currency, display_currency, api_url, updated_at
         FROM finance_fx_settings WHERE id = 1",
        [],
        |row| {
            Ok(FxSettings {
                base_currency: row.get(0)?,
                secondary_currency: row.get(1)?,
                display_currency: row.get(2)?,
                api_url: row.get(3)?,
                updated_at: row.get(4)?,
            })
        },
    )
    .unwrap_or_else(|_| FxSettings {
        base_currency: "AED".into(),
        secondary_currency: "INR".into(),
        display_currency: "AED".into(),
        api_url: "https://open.er-api.com/v6/latest/AED".into(),
        updated_at: Utc::now().to_rfc3339(),
    })
}

pub fn update_fx_settings(
    conn: &Connection,
    display_currency: &str,
    api_url: Option<&str>,
) -> Result<FxSettings, String> {
    let curr = match display_currency.trim().to_uppercase().as_str() {
        "INR" => "INR",
        _ => "AED",
    };
    let existing = get_fx_settings(conn);
    let url = api_url
        .map(str::trim)
        .filter(|s| s.starts_with("https://"))
        .unwrap_or(&existing.api_url)
        .to_string();
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO finance_fx_settings (id, base_currency, secondary_currency, display_currency, api_url, updated_at)
         VALUES (1, 'AED', 'INR', ?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET
            display_currency = excluded.display_currency,
            api_url = excluded.api_url,
            updated_at = excluded.updated_at",
        params![curr, url, now],
    )
    .map_err(|e| format!("Failed to update FX settings: {e}"))?;

    Ok(FxSettings {
        display_currency: curr.to_string(),
        api_url: url,
        updated_at: now,
        ..existing
    })
}

pub fn get_cached_fx_rate(conn: &Connection) -> ExchangeRateInfo {
    let res = conn.query_row(
        "SELECT pair, rate, inverse_rate, provider, fetched_at
         FROM finance_exchange_rates WHERE pair = 'AED_INR'",
        [],
        |row| {
            Ok(ExchangeRateInfo {
                pair: row.get(0)?,
                rate: Some(row.get(1)?),
                inverse_rate: Some(row.get(2)?),
                provider: row.get(3)?,
                fetched_at: Some(row.get(4)?),
                status: "cached".into(),
                error: None,
            })
        },
    );
    match res {
        Ok(info) => info,
        Err(_) => ExchangeRateInfo {
            pair: "AED_INR".into(),
            rate: None,
            inverse_rate: None,
            provider: "open.er-api.com".into(),
            fetched_at: None,
            status: "unavailable".into(),
            error: Some("No exchange rate fetched yet. Click Refresh when online.".into()),
        },
    }
}

pub fn save_cached_fx_rate(
    conn: &Connection,
    rate: f64,
    provider: &str,
) -> Result<ExchangeRateInfo, String> {
    if !rate.is_finite() || rate <= 0.0 {
        return Err("Invalid exchange rate.".into());
    }
    let inverse = 1.0 / rate;
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO finance_exchange_rates (pair, rate, inverse_rate, provider, fetched_at)
         VALUES ('AED_INR', ?1, ?2, ?3, ?4)
         ON CONFLICT(pair) DO UPDATE SET
            rate = excluded.rate,
            inverse_rate = excluded.inverse_rate,
            provider = excluded.provider,
            fetched_at = excluded.fetched_at",
        params![rate, inverse, provider, now],
    )
    .map_err(|e| format!("Failed to cache exchange rate: {e}"))?;

    Ok(ExchangeRateInfo {
        pair: "AED_INR".into(),
        rate: Some(rate),
        inverse_rate: Some(inverse),
        provider: provider.to_string(),
        fetched_at: Some(now),
        status: "live".into(),
        error: None,
    })
}

pub async fn fetch_live_fx_rate(api_url: &str) -> Result<(f64, String), String> {
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let mut req = client.get(api_url);
    // Optional env-based key if user configures a keyed provider
    if let Ok(key) = std::env::var("EXCHANGE_RATE_API_KEY") {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            req = req.bearer_auth(trimmed);
        }
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Exchange rate API unreachable: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Exchange rate API returned HTTP {}", resp.status()));
    }

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid exchange rate JSON: {e}"))?;

    // Supports both open.er-api.com (`rates.INR`) and exchangerate-api.com v6 (`conversion_rates.INR`)
    let inr_rate = json
        .get("rates")
        .and_then(|r| r.get("INR"))
        .or_else(|| json.get("conversion_rates").and_then(|r| r.get("INR")))
        .and_then(|v| v.as_f64())
        .ok_or_else(|| "INR rate missing in API response.".to_string())?;

    if !inr_rate.is_finite() || inr_rate <= 0.0 {
        return Err("API returned invalid INR rate.".into());
    }

    let provider = url::Url::parse(api_url)
        .ok()
        .and_then(|u| u.host_str().map(String::from))
        .unwrap_or_else(|| "exchange-rate-api".into());

    Ok((inr_rate, provider))
}

// ============================================================================
// RECURRING RULES CRUD
// ============================================================================

pub fn list_recurring_rules(conn: &Connection) -> Result<Vec<RecurringExpenseRule>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.name, r.amount, r.currency, r.category, r.entity,
                    r.frequency, r.custom_interval_days, r.due_day, r.start_date,
                    r.end_date, r.account_id, a.name, r.status, r.reminder_days_before,
                    r.notes, r.created_at, r.updated_at
             FROM finance_recurring_rules r
             LEFT JOIN finance_accounts a ON a.id = r.account_id
             ORDER BY CASE WHEN r.status = 'active' THEN 0 ELSE 1 END ASC, r.due_day ASC, r.name ASC",
        )
        .map_err(|e| format!("Failed to prepare recurring rules query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok(RecurringExpenseRule {
                id: row.get(0)?,
                name: row.get(1)?,
                amount: row.get(2)?,
                currency: row.get(3)?,
                category: row.get(4)?,
                entity: row.get(5)?,
                frequency: row.get(6)?,
                custom_interval_days: row.get(7)?,
                due_day: row.get(8)?,
                start_date: row.get(9)?,
                end_date: row.get(10)?,
                account_id: row.get(11)?,
                account_name: row.get(12)?,
                status: row.get(13)?,
                reminder_days_before: row.get(14)?,
                notes: row.get(15)?,
                created_at: row.get(16)?,
                updated_at: row.get(17)?,
            })
        })
        .map_err(|e| format!("Failed to query recurring rules: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to map recurring rules: {e}"))?;

    Ok(rows)
}

pub fn create_recurring_rule(
    conn: &Connection,
    input: CreateRecurringRuleInput,
) -> Result<RecurringExpenseRule, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Recurring expense name is required.".into());
    }
    if !input.amount.is_finite() || input.amount <= 0.0 {
        return Err("Amount must be greater than 0.".into());
    }
    let frequency = normalize_frequency(input.frequency.as_deref());
    let currency = normalize_currency(input.currency.as_deref());
    let entity = normalize_entity(input.entity.as_deref());
    let category = input
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("General")
        .to_string();
    let start_date = input
        .start_date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string());
    let parsed_start = NaiveDate::parse_from_str(&start_date, "%Y-%m-%d")
        .unwrap_or_else(|_| Local::now().date_naive());
    let due_day = input.due_day.unwrap_or(parsed_start.day() as i64).clamp(1, 31);
    let end_date = input
        .end_date
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let reminder_days_before = input.reminder_days_before.unwrap_or(3).clamp(0, 30);
    let notes = input.notes.unwrap_or_default().trim().to_string();
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    conn.execute(
        "INSERT INTO finance_recurring_rules (
            id, name, amount, currency, category, entity, frequency, custom_interval_days,
            due_day, start_date, end_date, account_id, status, reminder_days_before,
            notes, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'active', ?13, ?14, ?15, ?15)",
        params![
            id,
            name,
            round2(input.amount),
            currency,
            category,
            entity,
            frequency,
            input.custom_interval_days,
            due_day,
            start_date,
            end_date,
            input.account_id,
            reminder_days_before,
            notes,
            now
        ],
    )
    .map_err(|e| format!("Failed to create recurring rule: {e}"))?;

    // Immediately generate only the current month's occurrence (1 row per bill!)
    let _ = generate_upcoming_occurrences(conn, Local::now().date_naive(), 0);

    list_recurring_rules(conn)?
        .into_iter()
        .find(|r| r.id == id)
        .ok_or_else(|| "Created rule not found.".to_string())
}

pub fn update_recurring_rule(
    conn: &Connection,
    input: UpdateRecurringRuleInput,
) -> Result<RecurringExpenseRule, String> {
    let existing = list_recurring_rules(conn)?
        .into_iter()
        .find(|r| r.id == input.id)
        .ok_or_else(|| "Recurring rule not found.".to_string())?;

    let name = input
        .name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.name);
    let amount = input.amount.map(round2).unwrap_or(existing.amount);
    if amount <= 0.0 {
        return Err("Amount must be greater than 0.".into());
    }
    let currency = input
        .currency
        .map(|c| normalize_currency(Some(&c)))
        .unwrap_or(existing.currency);
    let category = input
        .category
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.category);
    let entity = input
        .entity
        .map(|s| normalize_entity(Some(&s)))
        .unwrap_or(existing.entity);
    let frequency = input
        .frequency
        .map(|f| normalize_frequency(Some(&f)))
        .unwrap_or(existing.frequency);
    let custom_interval_days = input.custom_interval_days.or(existing.custom_interval_days);
    let due_day = input.due_day.unwrap_or(existing.due_day).clamp(1, 31);
    let start_date = input.start_date.unwrap_or(existing.start_date);
    let end_date = input.end_date.unwrap_or(existing.end_date);
    let account_id = input.account_id.unwrap_or(existing.account_id);
    let status = input
        .status
        .map(|s| if s == "paused" { "paused" } else { "active" }.to_string())
        .unwrap_or(existing.status);
    let reminder_days_before = input
        .reminder_days_before
        .unwrap_or(existing.reminder_days_before)
        .clamp(0, 30);
    let notes = input.notes.unwrap_or(existing.notes);
    let now = Utc::now().to_rfc3339();

    conn.execute(
        "UPDATE finance_recurring_rules
         SET name = ?1, amount = ?2, currency = ?3, category = ?4, entity = ?5,
             frequency = ?6, custom_interval_days = ?7, due_day = ?8, start_date = ?9,
             end_date = ?10, account_id = ?11, status = ?12, reminder_days_before = ?13,
             notes = ?14, updated_at = ?15
         WHERE id = ?16",
        params![
            name,
            amount,
            currency,
            category,
            entity,
            frequency,
            custom_interval_days,
            due_day,
            start_date,
            end_date,
            account_id,
            status,
            reminder_days_before,
            notes,
            now,
            existing.id
        ],
    )
    .map_err(|e| format!("Failed to update recurring rule: {e}"))?;

    // Sync updated fields to existing UNPAID bill occurrences (never touch paid history!)
    let _ = conn.execute(
        "UPDATE finance_bill_occurrences
         SET name = ?1, amount = ?2, currency = ?3, category = ?4, entity = ?5,
             frequency = ?6, updated_at = ?7
         WHERE rule_id = ?8 AND status = 'unpaid'",
        params![name, amount, currency, category, entity, frequency, now, existing.id],
    );

    if status == "active" {
        let _ = generate_upcoming_occurrences(conn, Local::now().date_naive(), 0);
    }

    list_recurring_rules(conn)?
        .into_iter()
        .find(|r| r.id == existing.id)
        .ok_or_else(|| "Updated rule not found.".to_string())
}

pub fn delete_recurring_rule(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM finance_recurring_rules WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete recurring rule: {e}"))?;
    Ok(())
}

pub fn delete_bill_occurrence(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM finance_bill_occurrences WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete bill occurrence: {e}"))?;
    Ok(())
}

// ============================================================================
// SCHEDULE GENERATOR (IDEMPOTENT — NEVER AUTO-PAYS OR DEDUCTS)
// ============================================================================

pub fn generate_upcoming_occurrences(
    conn: &Connection,
    today: NaiveDate,
    horizon_days: i64,
) -> Result<usize, String> {
    // When horizon_days <= 0, cap strictly at the end of the current calendar month (1 row per monthly bill!)
    let horizon = if horizon_days <= 0 {
        let end_day = last_day_of_month(today.year(), today.month());
        NaiveDate::from_ymd_opt(today.year(), today.month(), end_day).unwrap_or(today)
    } else {
        today + Duration::days(horizon_days)
    };
    let rules = list_recurring_rules(conn)?;
    let now = Utc::now().to_rfc3339();
    let mut created = 0usize;

    for rule in rules {
        if rule.status != "active" {
            continue;
        }
        let Ok(start) = NaiveDate::parse_from_str(&rule.start_date, "%Y-%m-%d") else {
            continue;
        };
        let end_opt = rule
            .end_date
            .as_deref()
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());

        let mut cursor = start;
        // Align monthly/longer recurrences to preferred due_day on start month if >= start
        if matches!(
            rule.frequency.as_str(),
            "monthly" | "bimonthly" | "quarterly" | "half_yearly" | "yearly"
        ) {
            let max_d = last_day_of_month(start.year(), start.month());
            let target_d = (rule.due_day as u32).min(max_d).max(1);
            if let Some(aligned) = NaiveDate::from_ymd_opt(start.year(), start.month(), target_d) {
                cursor = if aligned >= start {
                    aligned
                } else {
                    advance_due_date(aligned, &rule.frequency, rule.due_day as u32, rule.custom_interval_days)
                };
            }
        }

        let mut safety = 0usize;
        while cursor <= horizon && safety < 60 {
            safety += 1;
            if let Some(end) = end_opt {
                if cursor > end {
                    break;
                }
            }
            let due_str = cursor.format("%Y-%m-%d").to_string();
            let id = Uuid::new_v4().to_string();
            let rows = conn
                .execute(
                    "INSERT OR IGNORE INTO finance_bill_occurrences (
                        id, rule_id, name, amount, currency, category, entity, due_date,
                        frequency, status, created_at, updated_at
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'unpaid', ?10, ?10)",
                    params![
                        id,
                        rule.id,
                        rule.name,
                        rule.amount,
                        rule.currency,
                        rule.category,
                        rule.entity,
                        due_str,
                        rule.frequency,
                        now
                    ],
                )
                .unwrap_or(0);
            created += rows;
            cursor = advance_due_date(cursor, &rule.frequency, rule.due_day as u32, rule.custom_interval_days);
        }
    }

    Ok(created)
}

// ============================================================================
// ONE-CLICK PAYMENT & UNDO (ATOMIC, DUPLICATE-SAFE)
// ============================================================================

pub fn mark_bill_paid(
    conn: &Connection,
    input: MarkBillPaidInput,
) -> Result<BillOccurrence, String> {
    let (rule_id, name, amount, currency, category, entity, status): (
        Option<String>,
        String,
        f64,
        String,
        String,
        String,
        String,
    ) = conn
        .query_row(
            "SELECT rule_id, name, amount, currency, category, entity, status
             FROM finance_bill_occurrences WHERE id = ?1",
            params![input.bill_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            },
        )
        .map_err(|_| "Bill occurrence not found.".to_string())?;

    // Strict duplicate-payment protection!
    if status == "paid" {
        return get_bill_by_id(conn, &input.bill_id);
    }

    let paid_date = input
        .paid_date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string());

    let cached_fx = get_cached_fx_rate(conn);
    let fx_rate = cached_fx.rate;

    // Create linked completed expense transaction (updates linked account balance)
    let tx = create_transaction(
        conn,
        CreateTransactionInput {
            account_id: input.account_id.clone(),
            tx_type: "expense".into(),
            amount,
            currency: Some(currency.clone()),
            category: Some(category),
            description: format!("Bill paid: {name}"),
            entity: Some(entity),
            tx_date: Some(paid_date.clone()),
            status: Some("completed".into()),
            is_recurring: Some(rule_id.is_some()),
            recurring_interval: Some("monthly".into()),
        },
    )?;

    // Preserve historical exchange rate on the transaction
    if let Some(rate) = fx_rate {
        let _ = conn.execute(
            "UPDATE finance_transactions SET exchange_rate_used = ?1 WHERE id = ?2",
            params![rate, tx.id],
        );
    }

    let now = Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE finance_bill_occurrences
         SET status = 'paid', paid_date = ?1, paid_account_id = ?2, linked_tx_id = ?3,
             exchange_rate_at_payment = ?4, updated_at = ?5
         WHERE id = ?6 AND status = 'unpaid'",
        params![paid_date, input.account_id, tx.id, fx_rate, now, input.bill_id],
    )
    .map_err(|e| format!("Failed to mark bill as paid: {e}"))?;

    get_bill_by_id(conn, &input.bill_id)
}

pub fn undo_bill_payment(conn: &Connection, bill_id: &str) -> Result<BillOccurrence, String> {
    let (status, amount, currency, paid_account_id, linked_tx_id): (
        String,
        f64,
        String,
        Option<String>,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT status, amount, currency, paid_account_id, linked_tx_id
             FROM finance_bill_occurrences WHERE id = ?1",
            params![bill_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )
        .map_err(|_| "Bill occurrence not found.".to_string())?;

    if status != "paid" {
        return get_bill_by_id(conn, bill_id);
    }

    let now = Utc::now().to_rfc3339();

    // Reverse linked account balance if currency matches
    if let Some(ref acc_id) = paid_account_id {
        if let Ok((acc_curr, acc_bal)) = conn.query_row(
            "SELECT currency, balance FROM finance_accounts WHERE id = ?1",
            params![acc_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?)),
        ) {
            if acc_curr.eq_ignore_ascii_case(&currency) {
                let _ = conn.execute(
                    "UPDATE finance_accounts SET balance = ?1, updated_at = ?2 WHERE id = ?3",
                    params![round2(acc_bal + amount), now, acc_id],
                );
            }
        }
    }

    // Delete linked expense transaction
    if let Some(ref tx_id) = linked_tx_id {
        let _ = conn.execute("DELETE FROM finance_transactions WHERE id = ?1", params![tx_id]);
    }

    // Mark bill unpaid again
    conn.execute(
        "UPDATE finance_bill_occurrences
         SET status = 'unpaid', paid_date = NULL, paid_account_id = NULL,
             linked_tx_id = NULL, exchange_rate_at_payment = NULL, updated_at = ?1
         WHERE id = ?2",
        params![now, bill_id],
    )
    .map_err(|e| format!("Failed to undo bill payment: {e}"))?;

    get_bill_by_id(conn, bill_id)
}

fn get_bill_by_id(conn: &Connection, id: &str) -> Result<BillOccurrence, String> {
    let today_str = Local::now().format("%Y-%m-%d").to_string();
    conn.query_row(
        "SELECT b.id, b.rule_id, b.name, b.amount, b.currency, b.category, b.entity,
                b.due_date, b.frequency, b.status, b.paid_date, b.paid_account_id,
                a.name, b.linked_tx_id, b.exchange_rate_at_payment
         FROM finance_bill_occurrences b
         LEFT JOIN finance_accounts a ON a.id = b.paid_account_id
         WHERE b.id = ?1",
        params![id],
        |row| map_bill_row(row, &today_str),
    )
    .map_err(|_| "Bill occurrence not found.".to_string())
}

fn map_bill_row(row: &rusqlite::Row<'_>, today_str: &str) -> rusqlite::Result<BillOccurrence> {
    let due_date: String = row.get(7)?;
    let status: String = row.get(9)?;
    let display_status = if status == "paid" {
        "paid"
    } else if due_date == today_str {
        "due_today"
    } else if due_date.as_str() < today_str {
        "overdue"
    } else {
        "upcoming"
    }
    .to_string();

    Ok(BillOccurrence {
        id: row.get(0)?,
        rule_id: row.get(1)?,
        name: row.get(2)?,
        amount: row.get(3)?,
        currency: row.get(4)?,
        category: row.get(5)?,
        entity: row.get(6)?,
        due_date,
        frequency: row.get(8)?,
        status,
        display_status,
        paid_date: row.get(10)?,
        paid_account_id: row.get(11)?,
        paid_account_name: row.get(12)?,
        linked_tx_id: row.get(13)?,
        exchange_rate_at_payment: row.get(14)?,
    })
}

// ============================================================================
// DASHBOARD & AI CONTEXT
// ============================================================================

pub fn get_bills_dashboard(conn: &Connection) -> Result<BillsDashboard, String> {
    let now_local = Local::now();
    let today = now_local.date_naive();
    let today_str = today.format("%Y-%m-%d").to_string();
    let month_prefix = now_local.format("%Y-%m").to_string();

    // Clean up future unpaid auto-generated bills beyond the current month (1 row per bill!)
    let end_day = last_day_of_month(today.year(), today.month());
    let month_end_str = NaiveDate::from_ymd_opt(today.year(), today.month(), end_day)
        .unwrap_or(today)
        .format("%Y-%m-%d")
        .to_string();
    let _ = conn.execute(
        "DELETE FROM finance_bill_occurrences WHERE status = 'unpaid' AND rule_id IS NOT NULL AND due_date > ?1",
        params![month_end_str],
    );

    // Ensure current month's occurrence exists (idempotent, never deducts balance)
    let _ = generate_upcoming_occurrences(conn, today, 0);

    let rules = list_recurring_rules(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.rule_id, b.name, b.amount, b.currency, b.category, b.entity,
                    b.due_date, b.frequency, b.status, b.paid_date, b.paid_account_id,
                    a.name, b.linked_tx_id, b.exchange_rate_at_payment
             FROM finance_bill_occurrences b
             LEFT JOIN finance_accounts a ON a.id = b.paid_account_id
             ORDER BY b.due_date ASC, b.name ASC",
        )
        .map_err(|e| format!("Failed to prepare bills query: {e}"))?;

    let all_bills: Vec<BillOccurrence> = stmt
        .query_map([], |row| map_bill_row(row, &today_str))
        .map_err(|e| format!("Failed to query bills: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to map bills: {e}"))?;

    let due_today: Vec<BillOccurrence> = all_bills
        .iter()
        .filter(|b| b.display_status == "due_today")
        .cloned()
        .collect();
    let overdue: Vec<BillOccurrence> = all_bills
        .iter()
        .filter(|b| b.display_status == "overdue")
        .cloned()
        .collect();
    let upcoming: Vec<BillOccurrence> = all_bills
        .iter()
        .filter(|b| b.display_status == "upcoming")
        .cloned()
        .collect();
    let paid_this_month: Vec<BillOccurrence> = all_bills
        .iter()
        .filter(|b| {
            b.status == "paid"
                && b.paid_date
                    .as_deref()
                    .map(|d| d.starts_with(&month_prefix))
                    .unwrap_or_else(|| b.due_date.starts_with(&month_prefix))
        })
        .cloned()
        .collect();

    let next_payment_due = due_today
        .first()
        .or_else(|| overdue.first())
        .or_else(|| upcoming.first())
        .cloned();

    let mut monthly_recurring_aed = 0.0;
    let mut monthly_recurring_inr = 0.0;
    for r in &rules {
        if r.status != "active" {
            continue;
        }
        let eq = monthly_equivalent(r.amount, &r.frequency, r.custom_interval_days);
        if r.currency == "INR" {
            monthly_recurring_inr += eq;
        } else {
            monthly_recurring_aed += eq;
        }
    }

    let paid_this_month_aed = round2(
        paid_this_month
            .iter()
            .filter(|b| b.currency == "AED")
            .map(|b| b.amount)
            .sum(),
    );
    let paid_this_month_inr = round2(
        paid_this_month
            .iter()
            .filter(|b| b.currency == "INR")
            .map(|b| b.amount)
            .sum(),
    );
    let upcoming_total_aed = round2(
        all_bills
            .iter()
            .filter(|b| {
                b.status == "unpaid"
                    && b.currency == "AED"
                    && b.due_date.starts_with(&month_prefix)
            })
            .map(|b| b.amount)
            .sum(),
    );
    let upcoming_total_inr = round2(
        all_bills
            .iter()
            .filter(|b| {
                b.status == "unpaid"
                    && b.currency == "INR"
                    && b.due_date.starts_with(&month_prefix)
            })
            .map(|b| b.amount)
            .sum(),
    );

    let overdue_count = overdue.len();
    let exchange_rate = get_cached_fx_rate(conn);
    let fx_settings = get_fx_settings(conn);

    Ok(BillsDashboard {
        due_today,
        upcoming,
        paid_this_month,
        overdue,
        all_bills,
        rules,
        next_payment_due,
        monthly_recurring_aed: round2(monthly_recurring_aed),
        monthly_recurring_inr: round2(monthly_recurring_inr),
        paid_this_month_aed,
        paid_this_month_inr,
        upcoming_total_aed,
        upcoming_total_inr,
        overdue_count,
        exchange_rate,
        fx_settings,
    })
}

pub fn build_ai_bills_and_fx_context(conn: &Connection) -> Result<String, String> {
    let dash = get_bills_dashboard(conn)?;
    let mut lines = Vec::new();
    lines.push("[BILLS, RECURRING EXPENSES & LIVE FX RATE]".to_string());
    if let Some(rate) = dash.exchange_rate.rate {
        lines.push(format!(
            "AED/INR Exchange Rate ({}): 1 AED = {:.4} INR | 1 INR = {:.4} AED (fetched: {})",
            dash.exchange_rate.status,
            rate,
            dash.exchange_rate.inverse_rate.unwrap_or(1.0 / rate),
            dash.exchange_rate.fetched_at.as_deref().unwrap_or("unknown")
        ));
    } else {
        lines.push("AED/INR Exchange Rate: unavailable (no cached rate yet). Do NOT invent a conversion rate.".into());
    }
    lines.push(format!(
        "Monthly Recurring Total: AED {:.2} | INR {:.2} | Paid This Month: AED {:.2} / INR {:.2} | Unpaid This Month: AED {:.2} / INR {:.2} | Overdue Count: {}",
        dash.monthly_recurring_aed,
        dash.monthly_recurring_inr,
        dash.paid_this_month_aed,
        dash.paid_this_month_inr,
        dash.upcoming_total_aed,
        dash.upcoming_total_inr,
        dash.overdue_count
    ));
    if !dash.overdue.is_empty() {
        lines.push("OVERDUE BILLS:".into());
        for b in dash.overdue.iter().take(8) {
            lines.push(format!("- {} ({} {:.2}) was due {} [UNPAID]", b.name, b.currency, b.amount, b.due_date));
        }
    }
    if !dash.due_today.is_empty() {
        lines.push("DUE TODAY:".into());
        for b in dash.due_today.iter().take(8) {
            lines.push(format!("- {} ({} {:.2}) due TODAY [UNPAID]", b.name, b.currency, b.amount));
        }
    }
    if !dash.upcoming.is_empty() {
        lines.push("UPCOMING BILLS:".into());
        for b in dash.upcoming.iter().take(10) {
            lines.push(format!("- {} ({} {:.2}) due {} [{}]", b.name, b.currency, b.amount, b.due_date, b.frequency));
        }
    }
    if !dash.paid_this_month.is_empty() {
        lines.push("PAID THIS MONTH:".into());
        for b in dash.paid_this_month.iter().take(10) {
            lines.push(format!(
                "- {} ({} {:.2}) paid on {}",
                b.name,
                b.currency,
                b.amount,
                b.paid_date.as_deref().unwrap_or(&b.due_date)
            ));
        }
    }
    Ok(lines.join("\n"))
}

// ============================================================================
// UNIT TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::finance::{CreateAccountInput, create_account, list_accounts, list_transactions};

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        db::run_migrations(&conn).unwrap();
        conn
    }

    #[test]
    fn test_recurring_generation_no_duplicates_and_no_auto_deduction() {
        let conn = setup_db();
        let acc = create_account(
            &conn,
            CreateAccountInput {
                name: "Primary".into(),
                account_type: Some("bank".into()),
                currency: Some("AED".into()),
                balance: Some(1000.0),
                entity: Some("Personal".into()),
                notes: None,
            },
        )
        .unwrap();

        let today = Local::now().date_naive();
        create_recurring_rule(
            &conn,
            CreateRecurringRuleInput {
                name: "Rent".into(),
                amount: 800.0,
                currency: Some("AED".into()),
                category: Some("Housing".into()),
                entity: Some("Personal".into()),
                frequency: Some("monthly".into()),
                custom_interval_days: None,
                due_day: Some(5),
                start_date: Some(today.format("%Y-%m-%d").to_string()),
                end_date: None,
                account_id: Some(acc.id.clone()),
                reminder_days_before: Some(3),
                notes: None,
            },
        )
        .unwrap();

        // Generating again must produce ZERO duplicates!
        let added_again = generate_upcoming_occurrences(&conn, today, 90).unwrap();
        assert_eq!(added_again, 0);

        // Balance must remain untouched until user explicitly marks bill as paid!
        let acc_after = list_accounts(&conn).unwrap().into_iter().find(|a| a.id == acc.id).unwrap();
        assert_eq!(acc_after.balance, 1000.0);
        assert!(list_transactions(&conn, None, None, None).unwrap().is_empty());
    }

    #[test]
    fn test_mark_paid_idempotent_and_undo_reverses_balance() {
        let conn = setup_db();
        let acc = create_account(
            &conn,
            CreateAccountInput {
                name: "Wallet".into(),
                account_type: Some("cash".into()),
                currency: Some("AED".into()),
                balance: Some(1000.0),
                entity: Some("Personal".into()),
                notes: None,
            },
        )
        .unwrap();
        let _ = save_cached_fx_rate(&conn, 23.0, "test-provider").unwrap();

        create_recurring_rule(
            &conn,
            CreateRecurringRuleInput {
                name: "Mess".into(),
                amount: 300.0,
                currency: Some("AED".into()),
                category: Some("Food".into()),
                entity: Some("Personal".into()),
                frequency: Some("monthly".into()),
                custom_interval_days: None,
                due_day: Some(1),
                start_date: Some(Local::now().format("%Y-%m-%d").to_string()),
                end_date: None,
                account_id: Some(acc.id.clone()),
                reminder_days_before: Some(2),
                notes: None,
            },
        )
        .unwrap();

        let dash = get_bills_dashboard(&conn).unwrap();
        let bill = dash.all_bills.first().unwrap().clone();

        // Mark paid twice -> must ONLY deduct once & create 1 transaction!
        let paid1 = mark_bill_paid(
            &conn,
            MarkBillPaidInput {
                bill_id: bill.id.clone(),
                paid_date: None,
                account_id: Some(acc.id.clone()),
            },
        )
        .unwrap();
        let _paid2 = mark_bill_paid(
            &conn,
            MarkBillPaidInput {
                bill_id: bill.id.clone(),
                paid_date: None,
                account_id: Some(acc.id.clone()),
            },
        )
        .unwrap();

        assert_eq!(paid1.status, "paid");
        assert_eq!(paid1.exchange_rate_at_payment, Some(23.0));
        assert_eq!(list_transactions(&conn, None, None, None).unwrap().len(), 1);
        assert_eq!(
            list_accounts(&conn).unwrap().into_iter().find(|a| a.id == acc.id).unwrap().balance,
            700.0
        );

        // Undo payment -> restores balance & removes linked tx!
        let undone = undo_bill_payment(&conn, &bill.id).unwrap();
        assert_eq!(undone.status, "unpaid");
        assert_eq!(list_transactions(&conn, None, None, None).unwrap().len(), 0);
        assert_eq!(
            list_accounts(&conn).unwrap().into_iter().find(|a| a.id == acc.id).unwrap().balance,
            1000.0
        );
    }

    #[test]
    fn test_fx_never_fabricates_when_empty() {
        let conn = setup_db();
        let info = get_cached_fx_rate(&conn);
        assert_eq!(info.status, "unavailable");
        assert!(info.rate.is_none());
    }
}
