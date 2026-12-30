use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::repository;

pub const MEMORY_CATEGORIES: &[&str] = &[
    "personal",
    "people",
    "business",
    "client",
    "project",
    "date",
    "preference",
    "plan",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRecord {
    pub id: String,
    pub category: String,
    pub subject: String,
    pub fact: String,
    pub source_type: String,
    pub source_id: Option<String>,
    pub source_label: String,
    pub source_available: bool,
    pub confidence: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateMemoryInput {
    pub category: String,
    pub subject: String,
    pub fact: String,
    #[serde(default)]
    pub source_type: Option<String>,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub source_label: Option<String>,
    #[serde(default)]
    pub confidence: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMemoryInput {
    pub id: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub fact: Option<String>,
    #[serde(default)]
    pub confidence: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEntity {
    pub id: String,
    pub name: String,
    pub entity_type: String,
    pub summary: String,
    pub attributes_json: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySettings {
    pub auto_suggest: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteSnippetMatch {
    pub note_id: String,
    pub note_title: String,
    pub folder: String,
    pub snippet: String,
    pub score: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportMemoriesResult {
    pub imported_count: usize,
    pub skipped_duplicates: usize,
    pub entity_count: usize,
}

fn normalize_category(raw: &str) -> String {
    let low = raw.trim().to_lowercase();
    if MEMORY_CATEGORIES.contains(&low.as_str()) {
        low
    } else {
        "personal".to_string()
    }
}

fn normalize_source_type(raw: Option<&str>) -> String {
    match raw.map(|s| s.trim().to_lowercase()).as_deref() {
        Some("conversation") => "conversation".into(),
        Some("note") => "note".into(),
        Some("profile") => "profile".into(),
        _ => "manual".into(),
    }
}

fn normalize_confidence(raw: Option<&str>) -> String {
    match raw.map(|s| s.trim().to_lowercase()).as_deref() {
        Some("suggested") => "suggested".into(),
        Some("conflict") => "conflict".into(),
        _ => "verified".into(),
    }
}

fn row_to_memory(row: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryRecord> {
    let avail_int: i64 = row.get(7)?;
    Ok(MemoryRecord {
        id: row.get(0)?,
        category: row.get(1)?,
        subject: row.get(2)?,
        fact: row.get(3)?,
        source_type: row.get(4)?,
        source_id: row.get(5)?,
        source_label: row.get(6)?,
        source_available: avail_int != 0,
        confidence: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

pub fn list_memories(
    conn: &Connection,
    category: Option<&str>,
    query: Option<&str>,
) -> Result<Vec<MemoryRecord>, String> {
    let mut sql = String::from(
        "SELECT id, category, subject, fact, source_type, source_id, source_label,
                source_available, confidence, created_at, updated_at
         FROM memories WHERE 1=1",
    );
    let mut binds: Vec<String> = Vec::new();
    if let Some(cat) = category.map(str::trim).filter(|s| !s.is_empty() && *s != "all") {
        sql.push_str(" AND category = ?");
        binds.push(normalize_category(cat));
    }
    if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        let like = format!("%{}%", q.to_lowercase());
        sql.push_str(
            " AND (LOWER(subject) LIKE ? OR LOWER(fact) LIKE ? OR LOWER(source_label) LIKE ?)",
        );
        binds.push(like.clone());
        binds.push(like.clone());
        binds.push(like);
    }
    sql.push_str(" ORDER BY updated_at DESC");

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare memory query: {e}"))?;
    let params_refs: Vec<&dyn rusqlite::ToSql> =
        binds.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
    let rows = stmt
        .query_map(params_refs.as_slice(), row_to_memory)
        .map_err(|e| format!("Failed to query memories: {e}"))?;

    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| format!("Failed to map memory row: {e}"))?);
    }
    Ok(out)
}

pub fn get_memory(conn: &Connection, id: &str) -> Result<MemoryRecord, String> {
    conn.query_row(
        "SELECT id, category, subject, fact, source_type, source_id, source_label,
                source_available, confidence, created_at, updated_at
         FROM memories WHERE id = ?1",
        params![id],
        row_to_memory,
    )
    .map_err(|e| format!("Memory not found: {e}"))
}

pub fn create_memory(conn: &Connection, input: CreateMemoryInput) -> Result<MemoryRecord, String> {
    let subject = input.subject.trim().to_string();
    let fact = input.fact.trim().to_string();
    if subject.is_empty() || fact.is_empty() {
        return Err("Memory subject and fact are required.".into());
    }
    let category = normalize_category(&input.category);
    let source_type = normalize_source_type(input.source_type.as_deref());
    let source_label = input.source_label.unwrap_or_default().trim().to_string();
    let confidence = normalize_confidence(input.confidence.as_deref());

    // Prevent exact duplicate facts for the same subject
    let existing_dup: Option<String> = conn
        .query_row(
            "SELECT id FROM memories WHERE LOWER(subject) = LOWER(?1) AND LOWER(fact) = LOWER(?2) LIMIT 1",
            params![subject, fact],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed to check duplicate memory: {e}"))?;
    if let Some(id) = existing_dup {
        return get_memory(conn, &id);
    }

    let id = format!("mem-{}", Uuid::new_v4());
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO memories (id, category, subject, fact, source_type, source_id, source_label,
                               source_available, confidence, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9, ?9)",
        params![
            id,
            category,
            subject,
            fact,
            source_type,
            input.source_id,
            source_label,
            confidence,
            now
        ],
    )
    .map_err(|e| format!("Failed to save memory: {e}"))?;

    // Auto-upsert entity record for people/businesses/clients/projects
    let entity_type = match category.as_str() {
        "people" => Some("person"),
        "business" => Some("business"),
        "client" => Some("client"),
        "project" => Some("project"),
        _ => None,
    };
    if let Some(et) = entity_type {
        let _ = upsert_entity(conn, &subject, et, &fact);
    }

    get_memory(conn, &id)
}

pub fn update_memory(conn: &Connection, input: UpdateMemoryInput) -> Result<MemoryRecord, String> {
    let existing = get_memory(conn, &input.id)?;
    let category = input
        .category
        .as_deref()
        .map(normalize_category)
        .unwrap_or(existing.category);
    let subject = input
        .subject
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.subject);
    let fact = input
        .fact
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(existing.fact);
    let confidence = input
        .confidence
        .as_deref()
        .map(|c| normalize_confidence(Some(c)))
        .unwrap_or(existing.confidence);
    let now = Utc::now().to_rfc3339();

    conn.execute(
        "UPDATE memories SET category = ?1, subject = ?2, fact = ?3, confidence = ?4, updated_at = ?5
         WHERE id = ?6",
        params![category, subject, fact, confidence, now, input.id],
    )
    .map_err(|e| format!("Failed to update memory: {e}"))?;

    get_memory(conn, &input.id)
}

pub fn delete_memory(conn: &Connection, id: &str) -> Result<(), String> {
    let affected = conn
        .execute("DELETE FROM memories WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete memory: {e}"))?;
    if affected == 0 {
        return Err("Memory not found.".into());
    }
    Ok(())
}

pub fn clear_all_memories(conn: &Connection) -> Result<usize, String> {
    let count = conn
        .execute("DELETE FROM memories", [])
        .map_err(|e| format!("Failed to clear memories: {e}"))?;
    let _ = conn.execute("DELETE FROM memory_relations", []);
    let _ = conn.execute("DELETE FROM memory_entities", []);
    Ok(count)
}

pub fn mark_note_source_unavailable(conn: &Connection, note_id: &str) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE memories SET source_available = 0, updated_at = ?1
         WHERE source_type = 'note' AND source_id = ?2",
        params![now, note_id],
    )
    .map_err(|e| format!("Failed to update memory source availability: {e}"))?;
    Ok(())
}

pub fn upsert_entity(
    conn: &Connection,
    name: &str,
    entity_type: &str,
    summary: &str,
) -> Result<MemoryEntity, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Entity name cannot be empty.".into());
    }
    let valid_type = match entity_type {
        "person" | "business" | "client" | "project" | "place" | "concept" => entity_type,
        _ => "concept",
    };
    let now = Utc::now().to_rfc3339();
    let existing_id: Option<String> = conn
        .query_row(
            "SELECT id FROM memory_entities WHERE LOWER(name) = LOWER(?1) LIMIT 1",
            params![trimmed],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed to query entity: {e}"))?;

    let id = if let Some(eid) = existing_id {
        conn.execute(
            "UPDATE memory_entities SET entity_type = ?1, summary = CASE WHEN summary = '' THEN ?2 ELSE summary END, updated_at = ?3 WHERE id = ?4",
            params![valid_type, summary.trim(), now, eid],
        )
        .map_err(|e| format!("Failed to update entity: {e}"))?;
        eid
    } else {
        let new_id = format!("ent-{}", Uuid::new_v4());
        conn.execute(
            "INSERT INTO memory_entities (id, name, entity_type, summary, attributes_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, '{}', ?5, ?5)",
            params![new_id, trimmed, valid_type, summary.trim(), now],
        )
        .map_err(|e| format!("Failed to insert entity: {e}"))?;
        new_id
    };

    conn.query_row(
        "SELECT id, name, entity_type, summary, attributes_json, created_at, updated_at
         FROM memory_entities WHERE id = ?1",
        params![id],
        |r| {
            Ok(MemoryEntity {
                id: r.get(0)?,
                name: r.get(1)?,
                entity_type: r.get(2)?,
                summary: r.get(3)?,
                attributes_json: r.get(4)?,
                created_at: r.get(5)?,
                updated_at: r.get(6)?,
            })
        },
    )
    .map_err(|e| format!("Failed to fetch entity: {e}"))
}

pub fn list_entities(conn: &Connection) -> Result<Vec<MemoryEntity>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, entity_type, summary, attributes_json, created_at, updated_at
             FROM memory_entities ORDER BY LOWER(name) ASC",
        )
        .map_err(|e| format!("Failed to prepare entities query: {e}"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(MemoryEntity {
                id: r.get(0)?,
                name: r.get(1)?,
                entity_type: r.get(2)?,
                summary: r.get(3)?,
                attributes_json: r.get(4)?,
                created_at: r.get(5)?,
                updated_at: r.get(6)?,
            })
        })
        .map_err(|e| format!("Failed to query entities: {e}"))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| format!("Failed to map entity row: {e}"))?);
    }
    Ok(out)
}

pub fn get_memory_settings(conn: &Connection) -> Result<MemorySettings, String> {
    conn.query_row(
        "SELECT auto_suggest, updated_at FROM memory_settings WHERE id = 1",
        [],
        |r| {
            let auto_int: i64 = r.get(0)?;
            Ok(MemorySettings {
                auto_suggest: auto_int != 0,
                updated_at: r.get(1)?,
            })
        },
    )
    .map_err(|e| format!("Failed to load memory settings: {e}"))
}

pub fn set_auto_suggest(conn: &Connection, enabled: bool) -> Result<MemorySettings, String> {
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE memory_settings SET auto_suggest = ?1, updated_at = ?2 WHERE id = 1",
        params![if enabled { 1 } else { 0 }, now],
    )
    .map_err(|e| format!("Failed to update memory settings: {e}"))?;
    get_memory_settings(conn)
}

fn extract_memory_keywords(text: &str) -> Vec<String> {
    let stopwords = [
        "the", "and", "for", "with", "that", "this", "what", "which", "who", "when",
        "where", "how", "why", "does", "did", "can", "tell", "about", "remember",
        "know", "you", "your", "mine", "my", "are", "was", "were", "from", "have",
        "has", "had", "please", "bhai", "mera", "meri", "mere", "kaun", "kya", "hai",
        "hain", "batao", "bata", "yaad", "rakhna", "memory", "discussed", "plan",
        "current", "person", "saved", "note", "notes", "info", "information",
    ];
    let normalized = text.to_lowercase().replace("'s", " ");
    let mut out = Vec::new();
    for tok in normalized.split(|c: char| !c.is_alphanumeric()) {
        if tok.len() >= 3 && !stopwords.contains(&tok) && !out.iter().any(|x| x == tok) {
            out.push(tok.to_string());
        }
    }
    out
}

/// Searches the FULL content of every saved note and returns focused windows around matches.
pub fn search_notes_with_snippets(
    conn: &Connection,
    query: &str,
    max_results: usize,
) -> Result<Vec<NoteSnippetMatch>, String> {
    let keywords = extract_memory_keywords(query);
    if keywords.is_empty() {
        return Ok(Vec::new());
    }
    let notes = repository::list_notes(conn)?;
    let mut matches = Vec::new();

    for note in notes {
        let title_low = note.title.to_lowercase();
        let content_low = note.content.to_lowercase();
        let mut score = 0_usize;
        let mut best_pos: Option<usize> = None;

        for kw in &keywords {
            if title_low.contains(kw.as_str()) {
                score += 3;
            }
            if let Some(pos) = content_low.find(kw.as_str()) {
                score += 2;
                if best_pos.is_none() {
                    best_pos = Some(pos);
                }
            }
        }
        if score == 0 {
            continue;
        }

        let snippet = if let Some(byte_pos) = best_pos {
            // Safely slice around the matched byte position using char boundaries
            let chars: Vec<(usize, char)> = note.content.char_indices().collect();
            let char_idx = chars
                .iter()
                .position(|(b, _)| *b >= byte_pos)
                .unwrap_or(0);
            let start_char = char_idx.saturating_sub(140);
            let end_char = (char_idx + 240).min(chars.len());
            let start_byte = chars.get(start_char).map(|(b, _)| *b).unwrap_or(0);
            let end_byte = chars
                .get(end_char)
                .map(|(b, _)| *b)
                .unwrap_or(note.content.len());
            let raw = note.content[start_byte..end_byte]
                .replace('\n', " ")
                .trim()
                .to_string();
            let prefix = if start_char > 0 { "…" } else { "" };
            let suffix = if end_char < chars.len() { "…" } else { "" };
            format!("{prefix}{raw}{suffix}")
        } else {
            let preview: String = note.content.chars().take(280).collect();
            preview.replace('\n', " ").trim().to_string()
        };

        matches.push(NoteSnippetMatch {
            note_id: note.id,
            note_title: note.title,
            folder: note.folder,
            snippet,
            score,
        });
    }

    matches.sort_by(|a, b| b.score.cmp(&a.score));
    matches.truncate(max_results);
    Ok(matches)
}

/// Handles explicit user requests like "Remember this: ..." / "Yaad rakhna ..." / "Forget ...".
pub fn try_handle_memory_command(
    conn: &Connection,
    message: &str,
    conversation_id: &str,
) -> Result<Option<String>, String> {
    let trimmed = message.trim();
    let lower = trimmed.to_lowercase();

    // Explicit forget command
    for forget_prefix in ["forget about ", "forget that ", "forget "] {
        if lower.starts_with(forget_prefix) {
            let target = trimmed[forget_prefix.len()..]
                .trim()
                .trim_end_matches(['.', '!', '?']);
            if target.len() < 3 {
                return Ok(None);
            }
            let matching = list_memories(conn, None, Some(target))?;
            if matching.is_empty() {
                return Ok(Some(format!(
                    "I didn't find any saved memory matching \"{target}\"."
                )));
            }
            let deleted_count = matching.len();
            for m in matching {
                let _ = delete_memory(conn, &m.id);
            }
            return Ok(Some(format!(
                "Done! I deleted {deleted_count} saved memory record(s) related to \"{target}\"."
            )));
        }
    }

    // Explicit remember command
    let remember_triggers = [
        "remember this:",
        "remember this -",
        "remember this ",
        "remember that ",
        "keep this in your memory:",
        "keep this in your memory",
        "save this in memory:",
        "save this information:",
        "yaad rakhna:",
        "yaad rakhna ki ",
        "yaad rakhna ",
    ];
    for trigger in remember_triggers {
        if lower.starts_with(trigger) {
            let content = trimmed[trigger.len()..].trim().trim_end_matches('.').to_string();
            if content.len() < 4 {
                return Ok(Some("Sure — what would you like me to remember?".into()));
            }
            let (category, subject) = infer_category_and_subject(&content);
            let saved = create_memory(
                conn,
                CreateMemoryInput {
                    category,
                    subject: subject.clone(),
                    fact: content.clone(),
                    source_type: Some("conversation".into()),
                    source_id: Some(conversation_id.to_string()),
                    source_label: Some("AI Conversation".into()),
                    confidence: Some("verified".into()),
                },
            )?;
            // Verify persistence via read-back
            let verified = get_memory(conn, &saved.id)?;
            return Ok(Some(format!(
                "Saved to my persistent memory under **{}** ({}): \"{}\". I'll remember this across new chats and restarts.",
                verified.subject, verified.category, verified.fact
            )));
        }
    }

    Ok(None)
}

fn infer_category_and_subject(fact: &str) -> (String, String) {
    let low = fact.to_lowercase();
    let category = if low.contains("client") || low.contains("retainer") {
        "client"
    } else if low.contains("company") || low.contains("business") || low.contains("venture") || low.contains("brand") || low.contains("startup") || low.contains("agency") {
        "business"
    } else if low.contains("project") || low.contains("goal") || low.contains("target") {
        "project"
    } else if low.contains("wife") || low.contains("girlfriend") || low.contains("partner") || low.contains("friend") || low.contains("brother") || low.contains("sister") || low.contains("relationship") || low.contains("co-founder") {
        "people"
    } else if low.contains("prefer") || low.contains("like") || low.contains("routine") || low.contains("schedule") {
        "preference"
    } else if low.contains("birthday") || low.contains("anniversary") || low.contains("deadline") || low.contains("exam") {
        "date"
    } else if low.contains("plan") {
        "plan"
    } else {
        "personal"
    };

    // Simple capitalized-name heuristic for subject (first multi-char capitalized word not at filler start)
    let skip = ["The", "My", "I", "We", "He", "She", "This", "That", "In", "On", "At", "For", "Always", "Never", "Please"];
    let subject = fact
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .find(|w| {
            w.len() >= 3
                && w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false)
                && !skip.contains(w)
        })
        .unwrap_or("General")
        .to_string();

    (category.to_string(), subject)
}

/// Deterministic fast-path lookup for memory/entity questions like:
/// "Who is Alex?", "Tell me about Studio App", "What do you remember about Acme Labs?"
pub fn try_answer_memory_query(conn: &Connection, message: &str) -> Result<Option<String>, String> {
    let trimmed = message.trim();
    let lower = trimmed.to_lowercase();
    if lower.split_whitespace().count() > 16 {
        return Ok(None);
    }

    let is_memory_question = [
        "who is ",
        "who's ",
        "who are ",
        "kaun hai",
        "tell me about ",
        "what do you remember about ",
        "what do you know about ",
        "what did i tell you about ",
        "you know ",
        "do you remember ",
        "do you know ",
        "about my business",
        "my business",
        "my current goals",
        "what are my goals",
    ]
    .iter()
    .any(|p| lower.contains(p));

    if !is_memory_question {
        return Ok(None);
    }

    let keywords = extract_memory_keywords(trimmed);
    if keywords.is_empty() && !lower.contains("business") && !lower.contains("goals") {
        return Ok(None);
    }

    let search_term = if !keywords.is_empty() {
        keywords.join(" ")
    } else if lower.contains("business") {
        "business".to_string()
    } else {
        "goal".to_string()
    };

    // 1. Search structured persistent memories
    let all_memories = list_memories(conn, None, None)?;
    let mut mem_hits: Vec<(&MemoryRecord, usize)> = all_memories
        .iter()
        .filter_map(|m| {
            let sub_low = m.subject.to_lowercase();
            let fact_low = m.fact.to_lowercase();
            let score = keywords
                .iter()
                .map(|k| {
                    let s1 = if sub_low.contains(k.as_str()) { 3 } else { 0 };
                    let s2 = if fact_low.contains(k.as_str()) { 2 } else { 0 };
                    s1 + s2
                })
                .sum::<usize>();
            if score > 0 {
                Some((m, score))
            } else {
                None
            }
        })
        .collect();
    mem_hits.sort_by(|a, b| b.1.cmp(&a.1));

    // 2. Search full text of saved notes (NEVER limited to 180 chars)
    let note_hits = search_notes_with_snippets(conn, &search_term, 3)?;

    if mem_hits.is_empty() && note_hits.is_empty() {
        return Ok(None);
    }

    let mut sections: Vec<String> = Vec::new();
    if !mem_hits.is_empty() {
        let mut lines = vec!["From your persistent memory:".to_string()];
        for (m, _) in mem_hits.into_iter().take(4) {
            let avail_note = if m.source_available {
                ""
            } else {
                " *(source note was deleted)*"
            };
            let src = if m.source_label.is_empty() {
                String::new()
            } else {
                format!(" [{}]", m.source_label)
            };
            lines.push(format!("• **{}**: {}{src}{avail_note}", m.subject, m.fact));
        }
        sections.push(lines.join("\n"));
    }

    if !note_hits.is_empty() {
        let mut lines = Vec::new();
        for nh in note_hits.into_iter().take(2) {
            lines.push(format!(
                "From your note **\"{}\"** ({}):\n{}",
                nh.note_title, nh.folder, nh.snippet
            ));
        }
        sections.push(lines.join("\n\n"));
    }

    Ok(Some(sections.join("\n\n")))
}

/// Builds a compact, targeted memory + note-snippet context block for LLM turns.
pub fn build_relevant_memory_block(
    conn: &Connection,
    message: &str,
) -> Result<Option<String>, String> {
    let keywords = extract_memory_keywords(message);
    if keywords.is_empty() {
        return Ok(None);
    }

    let memories = list_memories(conn, None, None)?;
    let matched_mems: Vec<String> = memories
        .into_iter()
        .filter(|m| {
            let hay = format!("{} {}", m.subject, m.fact).to_lowercase();
            keywords.iter().any(|k| hay.contains(k.as_str()))
        })
        .take(5)
        .map(|m| {
            let src = if m.source_label.is_empty() {
                m.source_type
            } else {
                m.source_label
            };
            format!("- [{} | {}] {}: {}", m.category, src, m.subject, m.fact)
        })
        .collect();

    let note_hits = search_notes_with_snippets(conn, message, 2)?;
    let matched_notes: Vec<String> = note_hits
        .into_iter()
        .map(|n| format!("- [Note: \"{}\"] {}", n.note_title, n.snippet))
        .collect();

    if matched_mems.is_empty() && matched_notes.is_empty() {
        return Ok(None);
    }

    let mut out = vec!["<nexus_persistent_memory>".to_string()];
    out.extend(matched_mems);
    out.extend(matched_notes);
    out.push("</nexus_persistent_memory>".to_string());
    Ok(Some(out.join("\n")))
}

/// Extracts concise, structured facts from existing saved Notes into persistent memory
/// without duplicating already-saved memories.
pub fn import_memories_from_notes(conn: &Connection) -> Result<ImportMemoriesResult, String> {
    let notes = repository::list_notes(conn)?;
    let mut imported_count = 0_usize;
    let mut skipped_duplicates = 0_usize;

    for note in notes {
        let before = list_memories(conn, None, None)?.len();
        let sentences: Vec<&str> = note
            .content
            .split(['.', '\n'])
            .map(str::trim)
            .filter(|s| s.len() >= 30 && s.len() <= 320 && !s.starts_with('#'))
            .collect();

        for sentence in sentences.into_iter().take(12) {
            let clean = sentence.replace("**", "").replace('*', "").trim().to_string();
            let (category, subject) = infer_category_and_subject(&clean);
            let _ = create_memory(
                conn,
                CreateMemoryInput {
                    category,
                    subject,
                    fact: clean,
                    source_type: Some("note".into()),
                    source_id: Some(note.id.clone()),
                    source_label: Some(note.title.clone()),
                    confidence: Some("verified".into()),
                },
            )?;
        }
        let after = list_memories(conn, None, None)?.len();
        let added = after.saturating_sub(before);
        imported_count += added;
        if added == 0 {
            skipped_duplicates += 1;
        }
    }

    let entity_count = list_entities(conn)?.len();
    Ok(ImportMemoriesResult {
        imported_count,
        skipped_duplicates,
        entity_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::models::CreateNoteInput;

    #[test]
    fn persistent_memory_full_note_search_crud_and_deleted_note_flag() {
        let conn = Connection::open_in_memory().unwrap();
        db::init_connection(&conn).unwrap();

        // Seed a long note (>2,000 chars) where "Alex" is far beyond char 180
        let padding = "Background context about university studies and daily work routines. ".repeat(35);
        let note = repository::create_note(
            &conn,
            CreateNoteInput {
                title: "About Me".into(),
                content: Some(format!(
                    "{padding} My close collaborator Alex is studying architecture in Berlin. My side project is Studio App under Acme Labs."
                )),
                folder: Some("Personal".into()),
                pinned: Some(false),
                project_id: None,
            },
        )
        .unwrap();

        // 1. "Who is Alex?" must find Alex even past char 180 in the note
        let ans = try_answer_memory_query(&conn, "Who is Alex?")
            .unwrap()
            .expect("must retrieve Alex from full note");
        assert!(ans.contains("Alex"));
        assert!(ans.contains("Berlin"));
        assert!(ans.contains("About Me"));

        // 2. Explicit save via "Remember this: ..."
        let saved_reply = try_handle_memory_command(
            &conn,
            "Remember this: ClientX is a key client project for Acme Labs.",
            "conv-test-1",
        )
        .unwrap()
        .expect("should save memory");
        assert!(saved_reply.contains("ClientX"));

        // 3. Recall in a brand-new conversation (no chat history needed)
        let recall = try_answer_memory_query(&conn, "What do you remember about ClientX?")
            .unwrap()
            .expect("must recall ClientX from persistent memory");
        assert!(recall.contains("ClientX"));
        assert!(recall.contains("Acme Labs"));

        // 4. Edit memory & verify updated fact
        let mems = list_memories(&conn, None, Some("ClientX")).unwrap();
        assert_eq!(mems.len(), 1);
        let updated = update_memory(
            &conn,
            UpdateMemoryInput {
                id: mems[0].id.clone(),
                category: Some("client".into()),
                subject: Some("ClientX".into()),
                fact: Some("ClientX is a priority Q1 client retainer for Acme Labs.".into()),
                confidence: Some("verified".into()),
            },
        )
        .unwrap();
        assert!(updated.fact.contains("priority Q1 client retainer"));

        // 5. Import from note & delete source note -> source_available becomes false
        let imp = import_memories_from_notes(&conn).unwrap();
        assert!(imp.imported_count > 0);
        mark_note_source_unavailable(&conn, &note.id).unwrap();
        let note_mems = list_memories(&conn, None, Some("Alex")).unwrap();
        assert!(note_mems.iter().all(|m| !m.source_available));

        // 6. Forget / delete memory & verify no longer recalled
        let forget = try_handle_memory_command(&conn, "Forget ClientX", "conv-test-2")
            .unwrap()
            .expect("should forget memory");
        assert!(forget.contains("deleted"));
        assert!(list_memories(&conn, None, Some("ClientX")).unwrap().is_empty());
    }
}
