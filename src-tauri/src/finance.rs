use chrono::{Duration, Local, Timelike, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

// ============================================================================
// DATA MODELS
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceAccount {
    pub id: String,
    pub name: String,
    pub account_type: String, // "bank" | "cash" | "wallet" | "business"
    pub currency: String,     // "AED" | "INR" | "USD"
    pub balance: f64,
    pub entity: String,       // "personal" or business name
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAccountInput {
    pub name: String,
    pub account_type: Option<String>,
    pub currency: Option<String>,
    pub balance: Option<f64>,
    pub entity: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAccountInput {
    pub id: String,
    pub name: Option<String>,
    pub account_type: Option<String>,
    pub currency: Option<String>,
    pub balance: Option<f64>,
    pub entity: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceTransaction {
    pub id: String,
    pub account_id: Option<String>,
    pub account_name: Option<String>,
    pub tx_type: String, // "income" | "expense" | "expected_income"
    pub amount: f64,
    pub currency: String,
    pub category: String,
    pub description: String,
    pub entity: String,
    pub tx_date: String, // YYYY-MM-DD
    pub status: String,  // "completed" | "pending" | "expected"
    pub is_recurring: bool,
    pub recurring_interval: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTransactionInput {
    pub account_id: Option<String>,
    pub tx_type: String,
    pub amount: f64,
    pub currency: Option<String>,
    pub category: Option<String>,
    pub description: String,
    pub entity: Option<String>,
    pub tx_date: Option<String>,
    pub status: Option<String>,
    pub is_recurring: Option<bool>,
    pub recurring_interval: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTransactionInput {
    pub id: String,
    pub category: Option<String>,
    pub description: Option<String>,
    pub entity: Option<String>,
    pub status: Option<String>,
    pub tx_date: Option<String>,
    pub amount: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceLoan {
    pub id: String,
    pub direction: String, // "owed_by_me" | "owed_to_me"
    pub counterparty: String,
    pub principal_amount: f64,
    pub remaining_amount: f64,
    pub currency: String,
    pub due_date: Option<String>, // YYYY-MM-DD
    pub entity: String,
    pub status: String, // "active" | "paid" | "overdue"
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateLoanInput {
    pub direction: String,
    pub counterparty: String,
    pub principal_amount: f64,
    pub remaining_amount: Option<f64>,
    pub currency: Option<String>,
    pub due_date: Option<String>,
    pub entity: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordRepaymentInput {
    pub loan_id: String,
    pub amount: f64,
    pub account_id: Option<String>,
    pub tx_date: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceBudget {
    pub id: String,
    pub category: String,
    pub currency: String,
    pub monthly_limit: f64,
    pub entity: String,
    pub spent_this_month: f64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertBudgetInput {
    pub category: String,
    pub currency: Option<String>,
    pub monthly_limit: f64,
    pub entity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySpend {
    pub category: String,
    pub currency: String,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntitySummary {
    pub entity: String,
    pub currency: String,
    pub income: f64,
    pub expenses: f64,
    pub expected_income: f64,
    pub net: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthlyTrendPoint {
    pub month: String, // YYYY-MM
    pub currency: String,
    pub income: f64,
    pub expenses: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrencySummary {
    pub currency: String,
    pub available_balance: f64,
    pub monthly_income: f64,
    pub monthly_expenses: f64,
    pub expected_income: f64,
    pub upcoming_obligations: f64,
    pub outstanding_debt: f64,
    pub receivable_loans: f64,
    pub projected_eom_actual: f64,
    pub projected_eom_with_expected: f64,
    pub shortage_amount: f64,
    pub cash_flow_status: String, // "healthy" | "tight" | "deficit" | "no_data"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceAlert {
    pub id: String,
    pub severity: String, // "critical" | "warning" | "info"
    pub alert_type: String,
    pub title: String,
    pub detail: String,
    pub currency: Option<String>,
    pub amount: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyFinancialBriefing {
    pub greeting_line: String,
    pub summary_lines: Vec<String>,
    pub upcoming_obligations: Vec<String>,
    pub status_message: String,
    pub priority_action: String,
    pub has_shortage: bool,
    pub has_data: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceOverview {
    pub has_data: bool,
    pub currencies: Vec<CurrencySummary>,
    pub accounts: Vec<FinanceAccount>,
    pub upcoming_payments: Vec<FinanceTransaction>,
    pub loans: Vec<FinanceLoan>,
    pub budgets: Vec<FinanceBudget>,
    pub spending_by_category: Vec<CategorySpend>,
    pub entity_summaries: Vec<EntitySummary>,
    pub monthly_trend: Vec<MonthlyTrendPoint>,
    pub alerts: Vec<FinanceAlert>,
    pub briefing: DailyFinancialBriefing,
}

// ============================================================================
// NORMALIZATION HELPERS
// ============================================================================

pub fn normalize_currency(raw: Option<&str>) -> String {
    match raw.unwrap_or("AED").trim().to_uppercase().as_str() {
        "INR" => "INR".to_string(),
        "USD" => "USD".to_string(),
        "EUR" => "EUR".to_string(),
        "GBP" => "GBP".to_string(),
        "AED" => "AED".to_string(),
        other if !other.is_empty() && other.len() <= 5 => other.to_string(),
        _ => "AED".to_string(),
    }
}

pub fn normalize_entity(raw: Option<&str>) -> String {
    let trimmed = raw.unwrap_or("Personal").trim();
    if trimmed.is_empty() {
        "Personal".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn today_date_str() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn round2(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}

fn fmt_money(currency: &str, amount: f64) -> String {
    let rounded = round2(amount);
    if (rounded.fract()).abs() < 0.005 {
        format!("{currency} {:.0}", rounded)
    } else {
        format!("{currency} {:.2}", rounded)
    }
}

fn infer_category(description: &str, tx_type: &str) -> String {
    let d = description.to_lowercase();
    if d.contains("rent") || d.contains("housing") || d.contains("room") {
        return "Rent".into();
    }
    if d.contains("mess") || d.contains("food") || d.contains("dinner") || d.contains("lunch")
        || d.contains("grocery") || d.contains("groceries") || d.contains("restaurant")
        || d.contains("coffee")
    {
        return "Food".into();
    }
    if d.contains("uber") || d.contains("taxi") || d.contains("fuel") || d.contains("metro")
        || d.contains("bus") || d.contains("flight") || d.contains("transport")
    {
        return "Transport".into();
    }
    if d.contains("loan") || d.contains("debt") || d.contains("repay") || d.contains("emi") {
        return "Debt Repayment".into();
    }
    if d.contains("client") || d.contains("invoice") || d.contains("payment received")
        || d.contains("retainer")
    {
        return "Client Income".into();
    }
    if d.contains("sale") || d.contains("order") || d.contains("shop") || d.contains("revenue") {
        return "Sales".into();
    }
    if d.contains("salary") || d.contains("stipend") {
        return "Salary".into();
    }
    if d.contains("bill") || d.contains("electricity") || d.contains("wifi")
        || d.contains("internet") || d.contains("phone") || d.contains("utility")
    {
        return "Utilities".into();
    }
    if d.contains("tuition") || d.contains("university") || d.contains("exam")
        || d.contains("course") || d.contains("book")
    {
        return "Education".into();
    }
    if d.contains("software") || d.contains("domain") || d.contains("hosting")
        || d.contains("ads") || d.contains("marketing") || d.contains("subscription")
    {
        return "Business & Software".into();
    }
    if tx_type == "income" || tx_type == "expected_income" {
        "Income".into()
    } else {
        "General".into()
    }
}

// ============================================================================
// CRUD: ACCOUNTS
// ============================================================================

pub fn list_accounts(conn: &Connection) -> Result<Vec<FinanceAccount>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, account_type, currency, balance, entity, notes, created_at, updated_at
             FROM finance_accounts
             ORDER BY currency ASC, entity ASC, name ASC",
        )
        .map_err(|e| format!("Failed to prepare accounts query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok(FinanceAccount {
                id: row.get(0)?,
                name: row.get(1)?,
                account_type: row.get(2)?,
                currency: row.get(3)?,
                balance: row.get(4)?,
                entity: row.get(5)?,
                notes: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            })
        })
        .map_err(|e| format!("Failed to query accounts: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to map accounts: {e}"))?;

    Ok(rows)
}

pub fn create_account(conn: &Connection, input: CreateAccountInput) -> Result<FinanceAccount, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Account name is required.".into());
    }
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let account_type = match input.account_type.as_deref().unwrap_or("bank").trim().to_lowercase().as_str() {
        "cash" => "cash",
        "wallet" => "wallet",
        "business" => "business",
        _ => "bank",
    };
    let currency = normalize_currency(input.currency.as_deref());
    let balance = round2(input.balance.unwrap_or(0.0));
    let entity = normalize_entity(input.entity.as_deref());
    let notes = input.notes.unwrap_or_default().trim().to_string();

    conn.execute(
        "INSERT INTO finance_accounts (id, name, account_type, currency, balance, entity, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        params![id, name, account_type, currency, balance, entity, notes, now],
    )
    .map_err(|e| format!("Failed to create account: {e}"))?;

    Ok(FinanceAccount {
        id,
        name: name.to_string(),
        account_type: account_type.to_string(),
        currency,
        balance,
        entity,
        notes,
        created_at: now.clone(),
        updated_at: now,
    })
}

pub fn update_account(conn: &Connection, input: UpdateAccountInput) -> Result<FinanceAccount, String> {
    let existing: FinanceAccount = conn
        .query_row(
            "SELECT id, name, account_type, currency, balance, entity, notes, created_at, updated_at
             FROM finance_accounts WHERE id = ?1",
            params![input.id],
            |row| {
                Ok(FinanceAccount {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    account_type: row.get(2)?,
                    currency: row.get(3)?,
                    balance: row.get(4)?,
                    entity: row.get(5)?,
                    notes: row.get(6)?,
                    created_at: row.get(7)?,
                    updated_at: row.get(8)?,
                })
            },
        )
        .map_err(|_| "Account not found.".to_string())?;

    let name = input.name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or(existing.name);
    let account_type = input.account_type.unwrap_or(existing.account_type);
    let currency = input.currency.map(|c| normalize_currency(Some(&c))).unwrap_or(existing.currency);
    let balance = round2(input.balance.unwrap_or(existing.balance));
    let entity = input.entity.map(|e| normalize_entity(Some(&e))).unwrap_or(existing.entity);
    let notes = input.notes.unwrap_or(existing.notes);
    let now = Utc::now().to_rfc3339();

    conn.execute(
        "UPDATE finance_accounts
         SET name = ?1, account_type = ?2, currency = ?3, balance = ?4, entity = ?5, notes = ?6, updated_at = ?7
         WHERE id = ?8",
        params![name, account_type, currency, balance, entity, notes, now, existing.id],
    )
    .map_err(|e| format!("Failed to update account: {e}"))?;

    Ok(FinanceAccount {
        id: existing.id,
        name,
        account_type,
        currency,
        balance,
        entity,
        notes,
        created_at: existing.created_at,
        updated_at: now,
    })
}

pub fn delete_account(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM finance_accounts WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete account: {e}"))?;
    Ok(())
}

// ============================================================================
// CRUD: TRANSACTIONS
// ============================================================================

pub fn list_transactions(
    conn: &Connection,
    limit: Option<usize>,
    currency_filter: Option<&str>,
    entity_filter: Option<&str>,
) -> Result<Vec<FinanceTransaction>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT t.id, t.account_id, a.name, t.tx_type, t.amount, t.currency, t.category,
                    t.description, t.entity, t.tx_date, t.status, t.is_recurring,
                    t.recurring_interval, t.created_at, t.updated_at
             FROM finance_transactions t
             LEFT JOIN finance_accounts a ON a.id = t.account_id
             ORDER BY t.tx_date DESC, t.created_at DESC",
        )
        .map_err(|e| format!("Failed to prepare transactions query: {e}"))?;

    let curr_f = currency_filter.map(|s| s.trim().to_uppercase()).filter(|s| !s.is_empty() && s != "ALL");
    let ent_f = entity_filter.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty() && s != "all");

    let rows: Vec<FinanceTransaction> = stmt
        .query_map([], |row| {
            Ok(FinanceTransaction {
                id: row.get(0)?,
                account_id: row.get(1)?,
                account_name: row.get(2)?,
                tx_type: row.get(3)?,
                amount: row.get(4)?,
                currency: row.get(5)?,
                category: row.get(6)?,
                description: row.get(7)?,
                entity: row.get(8)?,
                tx_date: row.get(9)?,
                status: row.get(10)?,
                is_recurring: row.get::<_, i64>(11)? != 0,
                recurring_interval: row.get(12)?,
                created_at: row.get(13)?,
                updated_at: row.get(14)?,
            })
        })
        .map_err(|e| format!("Failed to query transactions: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to map transactions: {e}"))?
        .into_iter()
        .filter(|t| {
            if let Some(ref c) = curr_f {
                if &t.currency.to_uppercase() != c {
                    return false;
                }
            }
            if let Some(ref e) = ent_f {
                if &t.entity.to_lowercase() != e {
                    return false;
                }
            }
            true
        })
        .take(limit.unwrap_or(200))
        .collect();

    Ok(rows)
}

pub fn create_transaction(
    conn: &Connection,
    input: CreateTransactionInput,
) -> Result<FinanceTransaction, String> {
    if !input.amount.is_finite() || input.amount <= 0.0 {
        return Err("Transaction amount must be greater than 0.".into());
    }
    let description = input.description.trim();
    if description.is_empty() {
        return Err("Transaction description is required.".into());
    }

    let tx_type = match input.tx_type.trim().to_lowercase().as_str() {
        "income" => "income",
        "expected_income" => "expected_income",
        "expense" => "expense",
        other => return Err(format!("Unsupported transaction type: {other}")),
    };

    // Never allow expected_income to be marked as completed received money automatically
    let status = if tx_type == "expected_income" {
        "expected".to_string()
    } else {
        match input.status.as_deref().unwrap_or("completed").trim().to_lowercase().as_str() {
            "pending" => "pending".to_string(),
            "expected" => "expected".to_string(),
            _ => "completed".to_string(),
        }
    };

    let amount = round2(input.amount);
    let currency = normalize_currency(input.currency.as_deref());
    let category = input
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| infer_category(description, tx_type));
    let entity = normalize_entity(input.entity.as_deref());
    let tx_date = input
        .tx_date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(today_date_str);
    let is_recurring = input.is_recurring.unwrap_or(false);
    let recurring_interval = if is_recurring {
        Some(
            input
                .recurring_interval
                .as_deref()
                .unwrap_or("monthly")
                .trim()
                .to_lowercase(),
        )
    } else {
        None
    };

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    conn.execute(
        "INSERT INTO finance_transactions (
            id, account_id, tx_type, amount, currency, category, description,
            entity, tx_date, status, is_recurring, recurring_interval, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
        params![
            id,
            input.account_id,
            tx_type,
            amount,
            currency,
            category,
            description,
            entity,
            tx_date,
            status,
            if is_recurring { 1 } else { 0 },
            recurring_interval,
            now
        ],
    )
    .map_err(|e| format!("Failed to create transaction: {e}"))?;

    // Adjust linked account balance ONLY for completed actual income/expense (never pending/expected)
    let mut account_name: Option<String> = None;
    if let Some(ref acc_id) = input.account_id {
        if let Ok((name, acc_curr, acc_bal)) = conn.query_row(
            "SELECT name, currency, balance FROM finance_accounts WHERE id = ?1",
            params![acc_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, f64>(2)?)),
        ) {
            account_name = Some(name);
            if status == "completed" && acc_curr.eq_ignore_ascii_case(&currency) {
                let delta = if tx_type == "income" { amount } else if tx_type == "expense" { -amount } else { 0.0 };
                let new_bal = round2(acc_bal + delta);
                let _ = conn.execute(
                    "UPDATE finance_accounts SET balance = ?1, updated_at = ?2 WHERE id = ?3",
                    params![new_bal, now, acc_id],
                );
            }
        }
    }

    Ok(FinanceTransaction {
        id,
        account_id: input.account_id,
        account_name,
        tx_type: tx_type.to_string(),
        amount,
        currency,
        category,
        description: description.to_string(),
        entity,
        tx_date,
        status,
        is_recurring,
        recurring_interval,
        created_at: now.clone(),
        updated_at: now,
    })
}

pub fn update_transaction(
    conn: &Connection,
    input: UpdateTransactionInput,
) -> Result<FinanceTransaction, String> {
    let existing = list_transactions(conn, Some(1000), None, None)?
        .into_iter()
        .find(|t| t.id == input.id)
        .ok_or_else(|| "Transaction not found.".to_string())?;

    let category = input
        .category
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.category);
    let description = input
        .description
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.description);
    let entity = input
        .entity
        .map(|s| normalize_entity(Some(&s)))
        .unwrap_or(existing.entity);
    let status = input
        .status
        .map(|s| s.trim().to_lowercase())
        .unwrap_or(existing.status);
    let tx_date = input
        .tx_date
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.tx_date);
    let amount = input.amount.map(round2).unwrap_or(existing.amount);
    let now = Utc::now().to_rfc3339();

    conn.execute(
        "UPDATE finance_transactions
         SET category = ?1, description = ?2, entity = ?3, status = ?4, tx_date = ?5, amount = ?6, updated_at = ?7
         WHERE id = ?8",
        params![category, description, entity, status, tx_date, amount, now, existing.id],
    )
    .map_err(|e| format!("Failed to update transaction: {e}"))?;

    Ok(FinanceTransaction {
        category,
        description,
        entity,
        status,
        tx_date,
        amount,
        updated_at: now,
        ..existing
    })
}

pub fn delete_transaction(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM finance_transactions WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete transaction: {e}"))?;
    Ok(())
}

// ============================================================================
// CRUD: LOANS
// ============================================================================

pub fn list_loans(conn: &Connection) -> Result<Vec<FinanceLoan>, String> {
    let today = today_date_str();
    let mut stmt = conn
        .prepare(
            "SELECT id, direction, counterparty, principal_amount, remaining_amount,
                    currency, due_date, entity, status, notes, created_at, updated_at
             FROM finance_loans
             ORDER BY CASE WHEN status = 'paid' THEN 1 ELSE 0 END ASC, due_date ASC, created_at DESC",
        )
        .map_err(|e| format!("Failed to prepare loans query: {e}"))?;

    let rows: Vec<FinanceLoan> = stmt
        .query_map([], |row| {
            let remaining: f64 = row.get(4)?;
            let due_date: Option<String> = row.get(6)?;
            let raw_status: String = row.get(8)?;
            let status = if remaining <= 0.009 || raw_status == "paid" {
                "paid".to_string()
            } else if let Some(ref d) = due_date {
                if d.as_str() < today.as_str() {
                    "overdue".to_string()
                } else {
                    "active".to_string()
                }
            } else {
                raw_status
            };
            Ok(FinanceLoan {
                id: row.get(0)?,
                direction: row.get(1)?,
                counterparty: row.get(2)?,
                principal_amount: row.get(3)?,
                remaining_amount: round2(remaining.max(0.0)),
                currency: row.get(5)?,
                due_date,
                entity: row.get(7)?,
                status,
                notes: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })
        .map_err(|e| format!("Failed to query loans: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to map loans: {e}"))?;

    Ok(rows)
}

pub fn create_loan(conn: &Connection, input: CreateLoanInput) -> Result<FinanceLoan, String> {
    if !input.principal_amount.is_finite() || input.principal_amount <= 0.0 {
        return Err("Loan amount must be greater than 0.".into());
    }
    let counterparty = input.counterparty.trim();
    if counterparty.is_empty() {
        return Err("Counterparty name is required.".into());
    }
    let direction = match input.direction.trim().to_lowercase().as_str() {
        "owed_to_me" | "lent" => "owed_to_me",
        _ => "owed_by_me",
    };
    let principal = round2(input.principal_amount);
    let remaining = round2(input.remaining_amount.unwrap_or(principal).max(0.0).min(principal));
    let currency = normalize_currency(input.currency.as_deref());
    let due_date = input
        .due_date
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let entity = normalize_entity(input.entity.as_deref());
    let notes = input.notes.unwrap_or_default().trim().to_string();
    let status = if remaining <= 0.009 { "paid" } else { "active" };
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    conn.execute(
        "INSERT INTO finance_loans (
            id, direction, counterparty, principal_amount, remaining_amount,
            currency, due_date, entity, status, notes, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
        params![id, direction, counterparty, principal, remaining, currency, due_date, entity, status, notes, now],
    )
    .map_err(|e| format!("Failed to create loan: {e}"))?;

    Ok(FinanceLoan {
        id,
        direction: direction.to_string(),
        counterparty: counterparty.to_string(),
        principal_amount: principal,
        remaining_amount: remaining,
        currency,
        due_date,
        entity,
        status: status.to_string(),
        notes,
        created_at: now.clone(),
        updated_at: now,
    })
}

pub fn record_loan_repayment(
    conn: &Connection,
    input: RecordRepaymentInput,
) -> Result<FinanceLoan, String> {
    if !input.amount.is_finite() || input.amount <= 0.0 {
        return Err("Repayment amount must be greater than 0.".into());
    }
    let loan = list_loans(conn)?
        .into_iter()
        .find(|l| l.id == input.loan_id)
        .ok_or_else(|| "Loan record not found.".to_string())?;

    let pay_amount = round2(input.amount.min(loan.remaining_amount));
    let new_remaining = round2((loan.remaining_amount - pay_amount).max(0.0));
    let new_status = if new_remaining <= 0.009 { "paid" } else { "active" };
    let now = Utc::now().to_rfc3339();

    conn.execute(
        "UPDATE finance_loans SET remaining_amount = ?1, status = ?2, updated_at = ?3 WHERE id = ?4",
        params![new_remaining, new_status, now, loan.id],
    )
    .map_err(|e| format!("Failed to update loan repayment: {e}"))?;

    // Record corresponding transaction automatically
    let tx_type = if loan.direction == "owed_by_me" {
        "expense"
    } else {
        "income"
    };
    let desc = match input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => format!("Loan repayment ({}) - {n}", loan.counterparty),
        None => format!("Loan repayment ({})", loan.counterparty),
    };
    let _ = create_transaction(
        conn,
        CreateTransactionInput {
            account_id: input.account_id,
            tx_type: tx_type.to_string(),
            amount: pay_amount,
            currency: Some(loan.currency.clone()),
            category: Some("Debt Repayment".to_string()),
            description: desc,
            entity: Some(loan.entity.clone()),
            tx_date: input.tx_date,
            status: Some("completed".to_string()),
            is_recurring: Some(false),
            recurring_interval: None,
        },
    )?;

    Ok(FinanceLoan {
        remaining_amount: new_remaining,
        status: new_status.to_string(),
        updated_at: now,
        ..loan
    })
}

pub fn delete_loan(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM finance_loans WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete loan: {e}"))?;
    Ok(())
}

// ============================================================================
// CRUD: BUDGETS
// ============================================================================

pub fn upsert_budget(conn: &Connection, input: UpsertBudgetInput) -> Result<FinanceBudget, String> {
    let category = input.category.trim();
    if category.is_empty() {
        return Err("Budget category is required.".into());
    }
    if !input.monthly_limit.is_finite() || input.monthly_limit <= 0.0 {
        return Err("Budget limit must be greater than 0.".into());
    }
    let currency = normalize_currency(input.currency.as_deref());
    let entity = normalize_entity(input.entity.as_deref());
    let limit = round2(input.monthly_limit);
    let now = Utc::now().to_rfc3339();
    let id = Uuid::new_v4().to_string();

    conn.execute(
        "INSERT INTO finance_budgets (id, category, currency, monthly_limit, entity, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
         ON CONFLICT(category, currency, entity) DO UPDATE SET
            monthly_limit = excluded.monthly_limit,
            updated_at = excluded.updated_at",
        params![id, category, currency, limit, entity, now],
    )
    .map_err(|e| format!("Failed to save budget: {e}"))?;

    Ok(FinanceBudget {
        id,
        category: category.to_string(),
        currency,
        monthly_limit: limit,
        entity,
        spent_this_month: 0.0,
        created_at: now.clone(),
        updated_at: now,
    })
}

pub fn delete_budget(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM finance_budgets WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete budget: {e}"))?;
    Ok(())
}

// ============================================================================
// DETERMINISTIC ANALYTICS, ALERTS & BRIEFING
// ============================================================================

pub fn get_finance_overview(conn: &Connection, now_local: chrono::DateTime<Local>) -> Result<FinanceOverview, String> {
    let today_str = now_local.format("%Y-%m-%d").to_string();
    let month_prefix = now_local.format("%Y-%m").to_string();
    let next_30_str = (now_local.date_naive() + Duration::days(30)).format("%Y-%m-%d").to_string();
    let next_14_str = (now_local.date_naive() + Duration::days(14)).format("%Y-%m-%d").to_string();

    let accounts = list_accounts(conn)?;
    let transactions = list_transactions(conn, Some(1000), None, None)?;
    let loans = list_loans(conn)?;

    let mut raw_budgets: Vec<FinanceBudget> = {
        let mut stmt = conn
            .prepare("SELECT id, category, currency, monthly_limit, entity, created_at, updated_at FROM finance_budgets ORDER BY currency ASC, category ASC")
            .map_err(|e| format!("Failed to query budgets: {e}"))?;
        stmt.query_map([], |row| {
            Ok(FinanceBudget {
                id: row.get(0)?,
                category: row.get(1)?,
                currency: row.get(2)?,
                monthly_limit: row.get(3)?,
                entity: row.get(4)?,
                spent_this_month: 0.0,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?
    };

    let has_data = !accounts.is_empty() || !transactions.is_empty() || !loans.is_empty() || !raw_budgets.is_empty();

    // Collect every currency present (never mix currencies!)
    let mut currency_set: BTreeSet<String> = BTreeSet::new();
    for a in &accounts {
        currency_set.insert(a.currency.clone());
    }
    for t in &transactions {
        currency_set.insert(t.currency.clone());
    }
    for l in &loans {
        currency_set.insert(l.currency.clone());
    }
    for b in &raw_budgets {
        currency_set.insert(b.currency.clone());
    }

    let mut upcoming_payments: Vec<FinanceTransaction> = transactions
        .iter()
        .filter(|t| t.tx_type == "expense" && t.status == "pending" && t.tx_date <= next_30_str)
        .cloned()
        .collect();
    upcoming_payments.sort_by(|a, b| a.tx_date.cmp(&b.tx_date));

    let mut currencies: Vec<CurrencySummary> = Vec::new();
    let mut alerts: Vec<FinanceAlert> = Vec::new();

    // Category spending this month
    let mut cat_map: BTreeMap<(String, String), f64> = BTreeMap::new();
    // Entity summary (all recorded + expected separately)
    let mut ent_map: BTreeMap<(String, String), (f64, f64, f64)> = BTreeMap::new();
    // Monthly trend (last 6 months)
    let mut trend_map: BTreeMap<(String, String), (f64, f64)> = BTreeMap::new();

    for t in &transactions {
        let tx_month = t.tx_date.chars().take(7).collect::<String>();
        let ent_key = (t.entity.clone(), t.currency.clone());
        let ent_entry = ent_map.entry(ent_key).or_insert((0.0, 0.0, 0.0));

        if t.tx_type == "income" && t.status == "completed" {
            ent_entry.0 += t.amount;
            let tr = trend_map.entry((tx_month.clone(), t.currency.clone())).or_insert((0.0, 0.0));
            tr.0 += t.amount;
        } else if t.tx_type == "expense" && t.status == "completed" {
            ent_entry.1 += t.amount;
            let tr = trend_map.entry((tx_month.clone(), t.currency.clone())).or_insert((0.0, 0.0));
            tr.1 += t.amount;
            if tx_month == month_prefix {
                *cat_map.entry((t.currency.clone(), t.category.clone())).or_insert(0.0) += t.amount;
            }
        } else if t.tx_type == "expected_income" || (t.tx_type == "income" && t.status == "expected") {
            ent_entry.2 += t.amount;
        }
    }

    for curr in &currency_set {
        let available_balance = round2(
            accounts
                .iter()
                .filter(|a| &a.currency == curr)
                .map(|a| a.balance)
                .sum(),
        );
        let monthly_income = round2(
            transactions
                .iter()
                .filter(|t| {
                    &t.currency == curr
                        && t.tx_type == "income"
                        && t.status == "completed"
                        && t.tx_date.starts_with(&month_prefix)
                })
                .map(|t| t.amount)
                .sum(),
        );
        let monthly_expenses = round2(
            transactions
                .iter()
                .filter(|t| {
                    &t.currency == curr
                        && t.tx_type == "expense"
                        && t.status == "completed"
                        && t.tx_date.starts_with(&month_prefix)
                })
                .map(|t| t.amount)
                .sum(),
        );
        let expected_income = round2(
            transactions
                .iter()
                .filter(|t| {
                    &t.currency == curr
                        && (t.tx_type == "expected_income"
                            || (t.tx_type == "income" && t.status == "expected"))
                })
                .map(|t| t.amount)
                .sum(),
        );
        let pending_exp_30d: f64 = upcoming_payments
            .iter()
            .filter(|t| &t.currency == curr)
            .map(|t| t.amount)
            .sum();
        let due_loans_30d: f64 = loans
            .iter()
            .filter(|l| {
                &l.currency == curr
                    && l.direction == "owed_by_me"
                    && l.status != "paid"
                    && l.due_date
                        .as_deref()
                        .map(|d| d <= next_30_str.as_str())
                        .unwrap_or(false)
            })
            .map(|l| l.remaining_amount)
            .sum();
        let upcoming_obligations = round2(pending_exp_30d + due_loans_30d);

        let outstanding_debt = round2(
            loans
                .iter()
                .filter(|l| &l.currency == curr && l.direction == "owed_by_me" && l.status != "paid")
                .map(|l| l.remaining_amount)
                .sum(),
        );
        let receivable_loans = round2(
            loans
                .iter()
                .filter(|l| &l.currency == curr && l.direction == "owed_to_me" && l.status != "paid")
                .map(|l| l.remaining_amount)
                .sum(),
        );

        let projected_eom_actual = round2(available_balance - upcoming_obligations);
        let projected_eom_with_expected = round2(projected_eom_actual + expected_income);
        let shortage_amount = if projected_eom_actual < 0.0 {
            round2(-projected_eom_actual)
        } else {
            0.0
        };

        let cash_flow_status = if !has_data {
            "no_data"
        } else if projected_eom_actual < 0.0 {
            "deficit"
        } else if upcoming_obligations > 0.0 && available_balance < upcoming_obligations * 1.25 {
            "tight"
        } else {
            "healthy"
        }
        .to_string();

        if shortage_amount > 0.0 {
            alerts.push(FinanceAlert {
                id: format!("shortage-{curr}"),
                severity: "critical".into(),
                alert_type: "insufficient_funds".into(),
                title: format!("Insufficient {curr} funds for upcoming obligations"),
                detail: format!(
                    "Available {} vs upcoming {}. Shortfall: {}.",
                    fmt_money(curr, available_balance),
                    fmt_money(curr, upcoming_obligations),
                    fmt_money(curr, shortage_amount)
                ),
                currency: Some(curr.clone()),
                amount: Some(shortage_amount),
            });
        } else if available_balance > 0.0 && available_balance < 500.0 && curr == "AED" {
            alerts.push(FinanceAlert {
                id: format!("low-bal-{curr}"),
                severity: "warning".into(),
                alert_type: "low_balance".into(),
                title: format!("Low available balance ({})", fmt_money(curr, available_balance)),
                detail: "Keep a buffer for unexpected daily expenses.".into(),
                currency: Some(curr.clone()),
                amount: Some(available_balance),
            });
        }

        currencies.push(CurrencySummary {
            currency: curr.clone(),
            available_balance,
            monthly_income,
            monthly_expenses,
            expected_income,
            upcoming_obligations,
            outstanding_debt,
            receivable_loans,
            projected_eom_actual,
            projected_eom_with_expected,
            shortage_amount,
            cash_flow_status,
        });
    }

    // Overdue & upcoming payment alerts
    for t in &upcoming_payments {
        if t.tx_date < today_str {
            alerts.push(FinanceAlert {
                id: format!("overdue-tx-{}", t.id),
                severity: "critical".into(),
                alert_type: "overdue_payment".into(),
                title: format!("Overdue payment: {}", t.description),
                detail: format!("{} was due on {}.", fmt_money(&t.currency, t.amount), t.tx_date),
                currency: Some(t.currency.clone()),
                amount: Some(t.amount),
            });
        } else if t.tx_date <= next_14_str {
            let is_rent = t.category.eq_ignore_ascii_case("rent")
                || t.description.to_lowercase().contains("rent");
            alerts.push(FinanceAlert {
                id: format!("upcoming-tx-{}", t.id),
                severity: if is_rent { "warning" } else { "info" }.into(),
                alert_type: if is_rent { "upcoming_rent" } else { "upcoming_payment" }.into(),
                title: format!("Upcoming: {}", t.description),
                detail: format!("{} due on {}.", fmt_money(&t.currency, t.amount), t.tx_date),
                currency: Some(t.currency.clone()),
                amount: Some(t.amount),
            });
        }
    }

    // Loan deadline & overdue alerts
    for l in &loans {
        if l.status == "paid" || l.direction != "owed_by_me" {
            continue;
        }
        if l.status == "overdue" {
            alerts.push(FinanceAlert {
                id: format!("overdue-loan-{}", l.id),
                severity: "critical".into(),
                alert_type: "overdue_loan".into(),
                title: format!("Overdue loan: {}", l.counterparty),
                detail: format!(
                    "{} remaining (was due {}).",
                    fmt_money(&l.currency, l.remaining_amount),
                    l.due_date.as_deref().unwrap_or("unspecified")
                ),
                currency: Some(l.currency.clone()),
                amount: Some(l.remaining_amount),
            });
        } else if let Some(ref d) = l.due_date {
            if d <= &next_14_str {
                alerts.push(FinanceAlert {
                    id: format!("due-loan-{}", l.id),
                    severity: "warning".into(),
                    alert_type: "loan_deadline".into(),
                    title: format!("Loan due soon: {}", l.counterparty),
                    detail: format!("{} remaining, due on {}.", fmt_money(&l.currency, l.remaining_amount), d),
                    currency: Some(l.currency.clone()),
                    amount: Some(l.remaining_amount),
                });
            }
        }
    }

    // Budget overruns
    for b in &mut raw_budgets {
        let spent = round2(
            transactions
                .iter()
                .filter(|t| {
                    t.tx_type == "expense"
                        && t.status == "completed"
                        && t.tx_date.starts_with(&month_prefix)
                        && t.currency.eq_ignore_ascii_case(&b.currency)
                        && t.category.eq_ignore_ascii_case(&b.category)
                        && (b.entity.eq_ignore_ascii_case("all")
                            || t.entity.eq_ignore_ascii_case(&b.entity))
                })
                .map(|t| t.amount)
                .sum(),
        );
        b.spent_this_month = spent;
        if spent > b.monthly_limit {
            let over = round2(spent - b.monthly_limit);
            alerts.push(FinanceAlert {
                id: format!("budget-{}", b.id),
                severity: "warning".into(),
                alert_type: "budget_overrun".into(),
                title: format!("Budget overrun: {}", b.category),
                detail: format!(
                    "Spent {} of {} limit (+{} over).",
                    fmt_money(&b.currency, spent),
                    fmt_money(&b.currency, b.monthly_limit),
                    fmt_money(&b.currency, over)
                ),
                currency: Some(b.currency.clone()),
                amount: Some(over),
            });
        }
    }

    let mut spending_by_category: Vec<CategorySpend> = cat_map
        .into_iter()
        .map(|((currency, category), amount)| CategorySpend {
            category,
            currency,
            amount: round2(amount),
        })
        .collect();
    spending_by_category.sort_by(|a, b| b.amount.partial_cmp(&a.amount).unwrap_or(std::cmp::Ordering::Equal));

    let entity_summaries: Vec<EntitySummary> = ent_map
        .into_iter()
        .map(|((entity, currency), (inc, exp, exp_inc))| EntitySummary {
            entity,
            currency,
            income: round2(inc),
            expenses: round2(exp),
            expected_income: round2(exp_inc),
            net: round2(inc - exp),
        })
        .collect();

    let monthly_trend: Vec<MonthlyTrendPoint> = trend_map
        .into_iter()
        .rev()
        .take(18)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|((month, currency), (inc, exp))| MonthlyTrendPoint {
            month,
            currency,
            income: round2(inc),
            expenses: round2(exp),
        })
        .collect();

    let briefing = build_daily_briefing(conn, now_local, &currencies, &upcoming_payments, &loans, has_data);

    Ok(FinanceOverview {
        has_data,
        currencies,
        accounts,
        upcoming_payments,
        loans,
        budgets: raw_budgets,
        spending_by_category,
        entity_summaries,
        monthly_trend,
        alerts,
        briefing,
    })
}

fn build_daily_briefing(
    conn: &Connection,
    now_local: chrono::DateTime<Local>,
    currencies: &[CurrencySummary],
    upcoming_payments: &[FinanceTransaction],
    loans: &[FinanceLoan],
    has_data: bool,
) -> DailyFinancialBriefing {
    let hour = now_local.hour();
    let salutation = if hour < 12 {
        "Good morning"
    } else if hour < 17 {
        "Good afternoon"
    } else {
        "Good evening"
    };

    let user_name: String = conn
        .query_row(
            "SELECT preferred_name FROM user_profile WHERE id = 'default'",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "there".to_string());

    if !has_data {
        return DailyFinancialBriefing {
            greeting_line: format!("{salutation}, {user_name}."),
            summary_lines: vec!["No financial accounts, transactions, or loans recorded yet.".into()],
            upcoming_obligations: vec![],
            status_message: "Add your current account balances, income, expenses, and upcoming bills in Finance to activate live Personal CFO insights.".into(),
            priority_action: "Add your first account balance to begin tracking cash flow.".into(),
            has_shortage: false,
            has_data: false,
        };
    }

    let summary_lines: Vec<String> = currencies
        .iter()
        .map(|c| {
            format!(
                "Available balance: {} (Upcoming 30d: {} • Debt: {})",
                fmt_money(&c.currency, c.available_balance),
                fmt_money(&c.currency, c.upcoming_obligations),
                fmt_money(&c.currency, c.outstanding_debt)
            )
        })
        .collect();

    let mut upcoming_lines: Vec<String> = upcoming_payments
        .iter()
        .take(5)
        .map(|t| format!("{}: {} (due {})", t.description, fmt_money(&t.currency, t.amount), t.tx_date))
        .collect();

    for l in loans.iter().filter(|l| l.direction == "owed_by_me" && l.status != "paid").take(3) {
        if let Some(ref d) = l.due_date {
            upcoming_lines.push(format!(
                "Loan to {}: {} (due {})",
                l.counterparty,
                fmt_money(&l.currency, l.remaining_amount),
                d
            ));
        }
    }

    let deficits: Vec<&CurrencySummary> = currencies.iter().filter(|c| c.shortage_amount > 0.0).collect();
    let (status_message, priority_action, has_shortage) = if !deficits.is_empty() {
        let msgs: Vec<String> = deficits
            .iter()
            .map(|d| fmt_money(&d.currency, d.shortage_amount))
            .collect();
        (
            "Your currently recorded funds are insufficient to cover all upcoming obligations.".into(),
            format!("Priority: Arrange the additional {}.", msgs.join(", ")),
            true,
        )
    } else if !upcoming_lines.is_empty() {
        (
            "Your recorded available funds currently cover your upcoming obligations.".into(),
            "Keep tracking daily spending to stay ahead of month-end.".into(),
            false,
        )
    } else {
        (
            "No pending obligations or shortages detected in the next 30 days.".into(),
            "Record recurring bills like rent or subscriptions for accurate cash flow forecasts.".into(),
            false,
        )
    };

    DailyFinancialBriefing {
        greeting_line: format!("{salutation}, {user_name}."),
        summary_lines,
        upcoming_obligations: upcoming_lines,
        status_message,
        priority_action,
        has_shortage,
        has_data: true,
    }
}

// ============================================================================
// AI CONTEXT SNAPSHOT (INJECTED INTO PERSONAL CFO CHAT)
// ============================================================================

pub fn is_finance_query(prompt: &str) -> bool {
    let p = prompt.to_lowercase();
    let keywords = [
        "money", "balance", "spend", "spent", "spending", "expense", "income", "earn", "earned",
        "revenue", "salary", "loan", "debt", "owe", "owed", "repay", "repayment", "rent", "mess",
        "budget", "afford", "cash flow", "cashflow", "payment", "payments", "bill", "bills",
        "next month", "next week", "aed", "inr", "usd", "finance", "financial", "cfo", "rupee",
        "dirham", "paise", "paisa", "kharcha", "udhaar", "udhar", "karza", "kamaya", "kitna paisa",
        "recurring", "unpaid", "paid", "overdue", "recharge", "subscription", "convert", "exchange", "rate",
    ];
    keywords.iter().any(|k| p.contains(k))
}

pub fn build_ai_finance_context(conn: &Connection) -> Result<String, String> {
    let ov = get_finance_overview(conn, Local::now())?;
    let mut lines = Vec::new();
    lines.push("[FINANCE MODULE - VERIFIED LIVE DATABASE SNAPSHOT]".to_string());
    lines.push("RULES: Never fabricate numbers. Preserve original currencies (AED, INR, USD). NEVER count expected income as received money. All finance writes require explicit user approval via proposal tools.".to_string());

    if !ov.has_data {
        lines.push("STATUS: No financial records exist yet in the NEXUS Finance database.".into());
        return Ok(lines.join("\n"));
    }

    lines.push("CURRENCY SUMMARIES:".into());
    for c in &ov.currencies {
        lines.push(format!(
            "- {}: Available={}, MonthlyIncome(actual)={}, MonthlyExpenses(actual)={}, ExpectedIncome(NOT received)={}, Upcoming30d={}, Debt(owed_by_me)={}, Receivable(owed_to_me)={}, ProjectedEOM(actual)={}, Shortage={}, Status={}",
            c.currency,
            fmt_money(&c.currency, c.available_balance),
            fmt_money(&c.currency, c.monthly_income),
            fmt_money(&c.currency, c.monthly_expenses),
            fmt_money(&c.currency, c.expected_income),
            fmt_money(&c.currency, c.upcoming_obligations),
            fmt_money(&c.currency, c.outstanding_debt),
            fmt_money(&c.currency, c.receivable_loans),
            fmt_money(&c.currency, c.projected_eom_actual),
            fmt_money(&c.currency, c.shortage_amount),
            c.cash_flow_status
        ));
    }

    if !ov.entity_summaries.is_empty() {
        lines.push("ENTITY BREAKDOWN (Personal / Businesses):".into());
        for e in &ov.entity_summaries {
            lines.push(format!(
                "- {} [{}]: Income={}, Expenses={}, Net={}, ExpectedIncome(not received)={}",
                e.entity,
                e.currency,
                fmt_money(&e.currency, e.income),
                fmt_money(&e.currency, e.expenses),
                fmt_money(&e.currency, e.net),
                fmt_money(&e.currency, e.expected_income)
            ));
        }
    }

    if !ov.spending_by_category.is_empty() {
        lines.push("TOP SPENDING CATEGORIES THIS MONTH:".into());
        for cs in ov.spending_by_category.iter().take(8) {
            lines.push(format!("- {}: {}", cs.category, fmt_money(&cs.currency, cs.amount)));
        }
    }

    if !ov.upcoming_payments.is_empty() {
        lines.push("UPCOMING PAYMENTS (Next 30 days):".into());
        for p in ov.upcoming_payments.iter().take(10) {
            lines.push(format!("- {} ({}) due {} [{}]", p.description, fmt_money(&p.currency, p.amount), p.tx_date, p.entity));
        }
    }

    let active_loans: Vec<&FinanceLoan> = ov.loans.iter().filter(|l| l.status != "paid").collect();
    if !active_loans.is_empty() {
        lines.push("ACTIVE LOANS:".into());
        for l in active_loans.iter().take(10) {
            lines.push(format!(
                "- {} [{}]: {} remaining of {} (due: {}, status: {})",
                l.counterparty,
                l.direction,
                fmt_money(&l.currency, l.remaining_amount),
                fmt_money(&l.currency, l.principal_amount),
                l.due_date.as_deref().unwrap_or("unspecified"),
                l.status
            ));
        }
    }

    if !ov.alerts.is_empty() {
        lines.push("ACTIVE ALERTS:".into());
        for a in ov.alerts.iter().take(8) {
            lines.push(format!("- [{}] {}: {}", a.severity.to_uppercase(), a.title, a.detail));
        }
    }

    if let Ok(bills_block) = crate::finance_bills::build_ai_bills_and_fx_context(conn) {
        lines.push(String::new());
        lines.push(bills_block);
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

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        db::run_migrations(&conn).unwrap();
        conn
    }

    #[test]
    fn test_balance_shortage_expected_income_and_currency_isolation() {
        let conn = setup_db();
        let now = Local::now();
        let due_soon = (now.date_naive() + Duration::days(5)).format("%Y-%m-%d").to_string();
        let tx_today = now.format("%Y-%m-%d").to_string();

        // Available balance: AED 800
        create_account(
            &conn,
            CreateAccountInput {
                name: "Primary Bank".into(),
                account_type: Some("bank".into()),
                currency: Some("AED".into()),
                balance: Some(800.0),
                entity: Some("Personal".into()),
                notes: None,
            },
        )
        .unwrap();

        // Separate INR account must NEVER mix with AED
        create_account(
            &conn,
            CreateAccountInput {
                name: "India Account".into(),
                account_type: Some("bank".into()),
                currency: Some("INR".into()),
                balance: Some(50000.0),
                entity: Some("Personal".into()),
                notes: None,
            },
        )
        .unwrap();

        // Upcoming rent AED 800 + mess AED 300 = AED 1100 -> Shortage AED 300
        create_transaction(
            &conn,
            CreateTransactionInput {
                account_id: None,
                tx_type: "expense".into(),
                amount: 800.0,
                currency: Some("AED".into()),
                category: Some("Rent".into()),
                description: "January rent".into(),
                entity: Some("Personal".into()),
                tx_date: Some(due_soon.clone()),
                status: Some("pending".into()),
                is_recurring: Some(true),
                recurring_interval: Some("monthly".into()),
            },
        )
        .unwrap();

        create_transaction(
            &conn,
            CreateTransactionInput {
                account_id: None,
                tx_type: "expense".into(),
                amount: 300.0,
                currency: Some("AED".into()),
                category: Some("Food".into()),
                description: "Mess payment".into(),
                entity: Some("Personal".into()),
                tx_date: Some(due_soon.clone()),
                status: Some("pending".into()),
                is_recurring: Some(true),
                recurring_interval: Some("monthly".into()),
            },
        )
        .unwrap();

        // Expected income AED 2000 must NOT count as received money!
        create_transaction(
            &conn,
            CreateTransactionInput {
                account_id: None,
                tx_type: "expected_income".into(),
                amount: 2000.0,
                currency: Some("AED".into()),
                category: Some("Client Income".into()),
                description: "Expected invoice".into(),
                entity: Some("Business A".into()),
                tx_date: Some(tx_today),
                status: None,
                is_recurring: Some(false),
                recurring_interval: None,
            },
        )
        .unwrap();

        let ov = get_finance_overview(&conn, now).unwrap();
        let aed = ov.currencies.iter().find(|c| c.currency == "AED").unwrap();
        let inr = ov.currencies.iter().find(|c| c.currency == "INR").unwrap();

        assert_eq!(aed.available_balance, 800.0);
        assert_eq!(aed.monthly_income, 0.0); // expected income NOT counted as received!
        assert_eq!(aed.expected_income, 2000.0);
        assert_eq!(aed.upcoming_obligations, 1100.0);
        assert_eq!(aed.shortage_amount, 300.0);
        assert_eq!(aed.cash_flow_status, "deficit");
        assert!(ov.briefing.has_shortage);
        assert!(ov.briefing.priority_action.contains("AED 300"));

        assert_eq!(inr.available_balance, 50000.0);
        assert_eq!(inr.shortage_amount, 0.0);
    }

    #[test]
    fn test_loan_repayment_and_budget_overrun_alert() {
        let conn = setup_db();
        let now = Local::now();
        let today = now.format("%Y-%m-%d").to_string();

        let acc = create_account(
            &conn,
            CreateAccountInput {
                name: "Cash".into(),
                account_type: Some("cash".into()),
                currency: Some("AED".into()),
                balance: Some(1000.0),
                entity: Some("Personal".into()),
                notes: None,
            },
        )
        .unwrap();

        let loan = create_loan(
            &conn,
            CreateLoanInput {
                direction: "owed_by_me".into(),
                counterparty: "Friend".into(),
                principal_amount: 500.0,
                remaining_amount: None,
                currency: Some("AED".into()),
                due_date: Some(today.clone()),
                entity: Some("Personal".into()),
                notes: None,
            },
        )
        .unwrap();

        upsert_budget(
            &conn,
            UpsertBudgetInput {
                category: "Debt Repayment".into(),
                currency: Some("AED".into()),
                monthly_limit: 150.0,
                entity: Some("Personal".into()),
            },
        )
        .unwrap();

        let updated_loan = record_loan_repayment(
            &conn,
            RecordRepaymentInput {
                loan_id: loan.id,
                amount: 200.0,
                account_id: Some(acc.id.clone()),
                tx_date: Some(today),
                notes: Some("Partial".into()),
            },
        )
        .unwrap();

        assert_eq!(updated_loan.remaining_amount, 300.0);
        assert_eq!(updated_loan.status, "active");

        let ov = get_finance_overview(&conn, now).unwrap();
        let updated_acc = ov.accounts.iter().find(|a| a.id == acc.id).unwrap();
        assert_eq!(updated_acc.balance, 800.0);
        assert!(ov.alerts.iter().any(|a| a.alert_type == "budget_overrun"));
    }

    #[test]
    fn test_entity_earnings_separation() {
        let conn = setup_db();
        create_transaction(
            &conn,
            CreateTransactionInput {
                account_id: None,
                tx_type: "income".into(),
                amount: 1500.0,
                currency: Some("USD".into()),
                category: Some("Client Income".into()),
                description: "Web project".into(),
                entity: Some("Agency Alpha".into()),
                tx_date: Some(today_date_str()),
                status: Some("completed".into()),
                is_recurring: None,
                recurring_interval: None,
            },
        )
        .unwrap();

        let ov = get_finance_overview(&conn, Local::now()).unwrap();
        let alpha = ov.entity_summaries.iter().find(|e| e.entity == "Agency Alpha").unwrap();
        assert_eq!(alpha.income, 1500.0);
        assert_eq!(alpha.currency, "USD");
    }
}
