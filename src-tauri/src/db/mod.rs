pub mod repository;
pub mod storage;

use chrono::{Duration, Local, Utc};
use rusqlite::{Connection, params};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const LATEST_SCHEMA_VERSION: i64 = 20;

pub struct DbState(pub Mutex<Connection>);

/// Opens (or creates) the SQLite database file at `db_path`, creates a backup if a
/// schema migration is pending, runs migrations, and seeds first-run data if empty.
pub fn init_database(db_path: &Path) -> Result<Connection, String> {
    if let Some(parent) = db_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create database directory: {e}"))?;
    }

    let existed = db_path.exists();
    let conn = Connection::open(db_path)
        .map_err(|e| format!("Failed to open SQLite database: {e}"))?;

    configure_pragmas(&conn)?;

    if existed {
        let current_ver = get_current_schema_version(&conn)?;
        if current_ver > 0 && current_ver < LATEST_SCHEMA_VERSION {
            create_backup(db_path, current_ver)?;
        }
    }

    run_migrations(&conn)?;
    seed_if_empty(&conn)?;
    Ok(conn)
}

/// Configures pragmas, applies pending schema migrations, and seeds first-run sample data if empty.
#[allow(dead_code)]
pub fn init_connection(conn: &Connection) -> Result<(), String> {
    configure_pragmas(conn)?;
    run_migrations(conn)?;
    seed_if_empty(conn)?;
    Ok(())
}

/// Enables and verifies `PRAGMA foreign_keys = ON` on the connection.
pub fn configure_pragmas(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "
        PRAGMA foreign_keys = ON;
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        ",
    )
    .map_err(|e| format!("Failed to configure SQLite pragmas: {e}"))?;

    let fk_enabled: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .map_err(|e| format!("Failed to verify PRAGMA foreign_keys: {e}"))?;

    if fk_enabled != 1 {
        return Err("SQLite foreign_keys pragma failed to enable".into());
    }

    Ok(())
}

fn get_current_schema_version(conn: &Connection) -> Result<i64, String> {
    let table_exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check schema_migrations table: {e}"))?;

    if !table_exists {
        return Ok(0);
    }

    let version: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to read schema version: {e}"))?;

    Ok(version)
}

fn create_backup(db_path: &Path, from_version: i64) -> Result<PathBuf, String> {
    let file_name = db_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("nexus.db");
    let backup_name = format!("{file_name}.bak-v{from_version}");
    let backup_path = db_path.with_file_name(backup_name);

    fs::copy(db_path, &backup_path)
        .map_err(|e| format!("Failed to create pre-migration database backup: {e}"))?;

    Ok(backup_path)
}

pub(crate) fn run_migrations(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL
        );
        ",
    )
    .map_err(|e| format!("Failed to create schema_migrations table: {e}"))?;

    let applied_v1: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 1)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v1: {e}"))?;

    if !applied_v1 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v1 transaction: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                phase TEXT NOT NULL DEFAULT 'Active',
                status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'completed')),
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS tasks (
                id TEXT PRIMARY KEY,
                project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
                title TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                category TEXT NOT NULL DEFAULT 'Personal',
                priority TEXT NOT NULL DEFAULT 'normal' CHECK (priority IN ('low', 'normal', 'high')),
                status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'completed')),
                due_at TEXT,
                completed_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS calendar_events (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                start_at TEXT NOT NULL,
                end_at TEXT,
                location TEXT NOT NULL DEFAULT '',
                event_type TEXT NOT NULL DEFAULT 'meeting' CHECK (event_type IN ('meeting', 'lecture', 'focus', 'reminder')),
                project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS notes (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                content TEXT NOT NULL DEFAULT '',
                folder TEXT NOT NULL DEFAULT 'General',
                pinned INTEGER NOT NULL DEFAULT 0,
                project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS activity_log (
                id TEXT PRIMARY KEY,
                action TEXT NOT NULL,
                entity_type TEXT NOT NULL,
                entity_title TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);
            CREATE INDEX IF NOT EXISTS idx_tasks_project_id ON tasks(project_id);
            CREATE INDEX IF NOT EXISTS idx_tasks_due_at ON tasks(due_at);
            CREATE INDEX IF NOT EXISTS idx_events_start_at ON calendar_events(start_at);
            CREATE INDEX IF NOT EXISTS idx_notes_pinned ON notes(pinned DESC, updated_at DESC);
            ",
        )
        .map_err(|e| format!("Failed to apply migration v1: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v1: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v1: {e}"))?;
    }

    let applied_v2: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 2)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v2: {e}"))?;

    if !applied_v2 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v2 transaction: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS project_milestones (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                title TEXT NOT NULL,
                completed INTEGER NOT NULL DEFAULT 0 CHECK (completed IN (0, 1)),
                due_at TEXT,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_milestones_project_id
                ON project_milestones(project_id, sort_order ASC, created_at ASC);
            CREATE INDEX IF NOT EXISTS idx_activity_created_at
                ON activity_log(created_at DESC);
            ",
        )
        .map_err(|e| format!("Failed to apply migration v2: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (2, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v2: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v2: {e}"))?;
    }

    let applied_v3: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 3)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v3: {e}"))?;

    if !applied_v3 {
        // Temporarily disable FK checks during SQLite table rebuild so child rows
        // referencing projects(id) remain intact while projects_new replaces projects.
        conn.execute_batch("PRAGMA foreign_keys = OFF;")
            .map_err(|e| format!("Failed to disable FK for v3 migration: {e}"))?;

        let result: Result<(), String> = (|| {
            let tx = conn
                .unchecked_transaction()
                .map_err(|e| format!("Failed to begin migration v3 transaction: {e}"))?;

            tx.execute_batch(
                "
                CREATE TABLE projects_new (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    phase TEXT NOT NULL DEFAULT 'Active',
                    status TEXT NOT NULL DEFAULT 'Active' CHECK (status IN ('Planning', 'Active', 'On Hold', 'Completed')),
                    priority TEXT NOT NULL DEFAULT 'normal' CHECK (priority IN ('low', 'normal', 'high')),
                    start_date TEXT,
                    target_deadline TEXT,
                    color TEXT NOT NULL DEFAULT '#A9BCE1',
                    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );

                INSERT INTO projects_new (
                    id, name, description, phase, status, priority,
                    start_date, target_deadline, color, archived, created_at, updated_at
                )
                SELECT
                    id,
                    name,
                    description,
                    phase,
                    CASE
                        WHEN status = 'completed' OR status = 'Completed' THEN 'Completed'
                        WHEN status = 'Planning' THEN 'Planning'
                        WHEN status = 'On Hold' THEN 'On Hold'
                        ELSE 'Active'
                    END,
                    'normal',
                    NULL,
                    NULL,
                    '#A9BCE1',
                    0,
                    created_at,
                    updated_at
                FROM projects;

                DROP TABLE projects;
                ALTER TABLE projects_new RENAME TO projects;

                CREATE INDEX IF NOT EXISTS idx_projects_status ON projects(status, archived);
                CREATE INDEX IF NOT EXISTS idx_projects_deadline ON projects(target_deadline);
                ",
            )
            .map_err(|e| format!("Failed to apply migration v3: {e}"))?;

            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (3, ?1)",
                params![Utc::now().to_rfc3339()],
            )
            .map_err(|e| format!("Failed to record migration v3: {e}"))?;

            tx.commit()
                .map_err(|e| format!("Failed to commit migration v3: {e}"))?;
            Ok(())
        })();

        let _ = configure_pragmas(conn);
        result?;

        let fk_violations: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0))
            .map_err(|e| format!("Failed to verify foreign keys after v3: {e}"))?;
        if fk_violations > 0 {
            return Err(format!("Foreign key check failed with {fk_violations} violations after v3"));
        }
    }

    let applied_v4: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 4)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v4: {e}"))?;

    if !applied_v4 {
        conn.execute_batch("PRAGMA foreign_keys = OFF;")
            .map_err(|e| format!("Failed to disable FK for v4 migration: {e}"))?;

        let result: Result<(), String> = (|| {
            let tx = conn
                .unchecked_transaction()
                .map_err(|e| format!("Failed to begin migration v4 transaction: {e}"))?;

            tx.execute_batch(
                "
                CREATE TABLE tasks_new (
                    id TEXT PRIMARY KEY,
                    project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
                    title TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    category TEXT NOT NULL DEFAULT 'Personal',
                    priority TEXT NOT NULL DEFAULT 'normal' CHECK (priority IN ('low', 'normal', 'high')),
                    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'in_progress', 'completed')),
                    due_at TEXT,
                    completed_at TEXT,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );

                INSERT INTO tasks_new (
                    id, project_id, title, description, category, priority,
                    status, due_at, completed_at, created_at, updated_at
                )
                SELECT
                    id, project_id, title, description, category, priority,
                    status, due_at, completed_at, created_at, updated_at
                FROM tasks;

                DROP TABLE tasks;
                ALTER TABLE tasks_new RENAME TO tasks;

                CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);
                CREATE INDEX IF NOT EXISTS idx_tasks_project_id ON tasks(project_id);
                CREATE INDEX IF NOT EXISTS idx_tasks_due_at ON tasks(due_at);
                ",
            )
            .map_err(|e| format!("Failed to apply migration v4: {e}"))?;

            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (4, ?1)",
                params![Utc::now().to_rfc3339()],
            )
            .map_err(|e| format!("Failed to record migration v4: {e}"))?;

            tx.commit()
                .map_err(|e| format!("Failed to commit migration v4: {e}"))?;
            Ok(())
        })();

        let _ = configure_pragmas(conn);
        result?;

        let fk_violations: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0))
            .map_err(|e| format!("Failed to verify foreign keys after v4: {e}"))?;
        if fk_violations > 0 {
            return Err(format!("Foreign key check failed with {fk_violations} violations after v4"));
        }
    }

    let applied_v5: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 5)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v5: {e}"))?;

    if !applied_v5 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v5 transaction: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS ai_conversations (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                model TEXT NOT NULL DEFAULT 'qwen3:4b',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ai_messages (
                id TEXT PRIMARY KEY,
                conversation_id TEXT NOT NULL REFERENCES ai_conversations(id) ON DELETE CASCADE,
                role TEXT NOT NULL CHECK (role IN ('system', 'user', 'assistant')),
                content TEXT NOT NULL,
                model TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ai_proposals (
                id TEXT PRIMARY KEY,
                conversation_id TEXT NOT NULL REFERENCES ai_conversations(id) ON DELETE CASCADE,
                tool_name TEXT NOT NULL,
                arguments_json TEXT NOT NULL,
                summary TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected', 'executed', 'failed')),
                error_message TEXT,
                created_at TEXT NOT NULL,
                resolved_at TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_ai_conversations_updated
                ON ai_conversations(updated_at DESC);
            CREATE INDEX IF NOT EXISTS idx_ai_messages_conv
                ON ai_messages(conversation_id, created_at ASC);
            CREATE INDEX IF NOT EXISTS idx_ai_proposals_status
                ON ai_proposals(status, created_at DESC);
            ",
        )
        .map_err(|e| format!("Failed to apply migration v5: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (5, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v5: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v5: {e}"))?;
    }

    let applied_v6: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 6)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v6: {e}"))?;

    if !applied_v6 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v6 transaction: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS sync_cursors (
                provider TEXT PRIMARY KEY CHECK (provider IN ('google_calendar', 'google_tasks')),
                account_email TEXT,
                sync_token TEXT,
                last_synced_at TEXT,
                last_error TEXT,
                status TEXT NOT NULL DEFAULT 'idle' CHECK (status IN ('idle', 'syncing', 'error')),
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sync_conflicts (
                id TEXT PRIMARY KEY,
                entity_type TEXT NOT NULL CHECK (entity_type IN ('event', 'task')),
                local_id TEXT NOT NULL,
                remote_id TEXT NOT NULL,
                local_snapshot_json TEXT NOT NULL,
                remote_snapshot_json TEXT NOT NULL,
                detected_at TEXT NOT NULL,
                resolved_at TEXT,
                resolution TEXT CHECK (resolution IN ('keep_local', 'keep_remote', 'merged'))
            );

            ALTER TABLE tasks ADD COLUMN external_id TEXT;
            ALTER TABLE tasks ADD COLUMN external_list_id TEXT;
            ALTER TABLE tasks ADD COLUMN etag TEXT;
            ALTER TABLE tasks ADD COLUMN remote_updated_at TEXT;
            ALTER TABLE tasks ADD COLUMN sync_state TEXT NOT NULL DEFAULT 'local_only';
            ALTER TABLE tasks ADD COLUMN deleted_at TEXT;

            ALTER TABLE calendar_events ADD COLUMN external_id TEXT;
            ALTER TABLE calendar_events ADD COLUMN external_calendar_id TEXT;
            ALTER TABLE calendar_events ADD COLUMN etag TEXT;
            ALTER TABLE calendar_events ADD COLUMN remote_updated_at TEXT;
            ALTER TABLE calendar_events ADD COLUMN all_day INTEGER NOT NULL DEFAULT 0;
            ALTER TABLE calendar_events ADD COLUMN timezone TEXT;
            ALTER TABLE calendar_events ADD COLUMN sync_state TEXT NOT NULL DEFAULT 'local_only';
            ALTER TABLE calendar_events ADD COLUMN deleted_at TEXT;

            CREATE UNIQUE INDEX IF NOT EXISTS idx_tasks_external
                ON tasks(external_list_id, external_id)
                WHERE external_id IS NOT NULL;
            CREATE UNIQUE INDEX IF NOT EXISTS idx_events_external
                ON calendar_events(external_calendar_id, external_id)
                WHERE external_id IS NOT NULL;
            CREATE INDEX IF NOT EXISTS idx_sync_conflicts_unresolved
                ON sync_conflicts(resolved_at);
            ",
        )
        .map_err(|e| format!("Failed to apply migration v6: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (6, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v6: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v6: {e}"))?;
    }

    let applied_v7: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 7)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v7: {e}"))?;

    if !applied_v7 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v7 transaction: {e}"))?;

        tx.execute_batch(
            "
            ALTER TABLE sync_cursors ADD COLUMN selected_container_id TEXT;
            ALTER TABLE sync_cursors ADD COLUMN selected_container_name TEXT;
            ALTER TABLE calendar_events ADD COLUMN recurrence_rule TEXT;
            ",
        )
        .map_err(|e| format!("Failed to apply migration v7: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (7, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v7: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v7: {e}"))?;
    }

    let applied_v8: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 8)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v8: {e}"))?;

    if !applied_v8 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v8 transaction: {e}"))?;

        tx.execute_batch(
            "
            ALTER TABLE notes ADD COLUMN deleted_at TEXT;
            CREATE INDEX IF NOT EXISTS idx_notes_deleted_at ON notes(deleted_at);
            ",
        )
        .map_err(|e| format!("Failed to apply migration v8: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (8, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v8: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v8: {e}"))?;
    }

    let applied_v9: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 9)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v9: {e}"))?;

    if !applied_v9 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v9 transaction: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE sync_cursors_new (
                provider TEXT PRIMARY KEY CHECK (provider IN ('google_calendar', 'google_tasks', 'google_drive')),
                account_email TEXT,
                sync_token TEXT,
                last_synced_at TEXT,
                last_error TEXT,
                status TEXT NOT NULL DEFAULT 'idle' CHECK (status IN ('idle', 'syncing', 'error')),
                updated_at TEXT NOT NULL,
                selected_container_id TEXT,
                selected_container_name TEXT
            );
            INSERT INTO sync_cursors_new (
                provider, account_email, sync_token, last_synced_at, last_error, status, updated_at,
                selected_container_id, selected_container_name
            )
            SELECT
                provider, account_email, sync_token, last_synced_at, last_error, status, updated_at,
                selected_container_id, selected_container_name
            FROM sync_cursors;
            DROP TABLE sync_cursors;
            ALTER TABLE sync_cursors_new RENAME TO sync_cursors;
            ",
        )
        .map_err(|e| format!("Failed to apply migration v9: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (9, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v9: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v9: {e}"))?;
    }

    let applied_v10: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 10)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v10: {e}"))?;

    if !applied_v10 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v10 transaction: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS user_profile (
                id TEXT PRIMARY KEY,
                preferred_name TEXT NOT NULL DEFAULT '',
                work_context TEXT NOT NULL DEFAULT '',
                goals_priorities TEXT NOT NULL DEFAULT '',
                interests TEXT NOT NULL DEFAULT '',
                preferred_language TEXT NOT NULL DEFAULT 'Hinglish',
                personal_preferences TEXT NOT NULL DEFAULT '',
                additional_context TEXT NOT NULL DEFAULT '',
                enabled INTEGER NOT NULL DEFAULT 1,
                updated_at TEXT NOT NULL
            );
            ",
        )
        .map_err(|e| format!("Failed to apply migration v10: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (10, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v10: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v10: {e}"))?;
    }

    let applied_v11: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 11)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v11: {e}"))?;

    if !applied_v11 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v11 transaction: {e}"))?;

        tx.execute_batch(
            "
            ALTER TABLE ai_conversations ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
            CREATE INDEX IF NOT EXISTS idx_ai_conversations_pinned_updated
                ON ai_conversations(pinned DESC, updated_at DESC);
            ",
        )
        .map_err(|e| format!("Failed to apply migration v11: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (11, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v11: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v11: {e}"))?;
    }

    let applied_v12: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 12)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v12: {e}"))?;

    if !applied_v12 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v12 transaction: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS local_allowed_folders (
                id TEXT PRIMARY KEY,
                label TEXT NOT NULL,
                path TEXT NOT NULL UNIQUE,
                enabled INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS file_audit_logs (
                id TEXT PRIMARY KEY,
                operation TEXT NOT NULL,
                target_path TEXT NOT NULL,
                status TEXT NOT NULL,
                details TEXT,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_file_audit_logs_created_at
                ON file_audit_logs(created_at DESC);
            ",
        )
        .map_err(|e| format!("Failed to apply migration v12: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (12, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v12: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v12: {e}"))?;
    }

    let applied_v13: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 13)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v13: {e}"))?;

    if !applied_v13 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v13 transaction: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS ai_briefing_cache (
                id TEXT PRIMARY KEY,
                fingerprint TEXT NOT NULL,
                local_date TEXT NOT NULL,
                greeting_period TEXT NOT NULL,
                briefing_json TEXT NOT NULL,
                generated_at TEXT NOT NULL
            );
            ",
        )
        .map_err(|e| format!("Failed to apply migration v13: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (13, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v13: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v13: {e}"))?;
    }

    let applied_v14: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 14)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v14: {e}"))?;

    if !applied_v14 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v14 transaction: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS ai_usage_logs (
                id TEXT PRIMARY KEY,
                request_id TEXT NOT NULL,
                conversation_id TEXT,
                attempt_index INTEGER NOT NULL DEFAULT 1,
                model TEXT NOT NULL,
                input_tokens INTEGER,
                output_tokens INTEGER,
                total_tokens INTEGER,
                metadata_available INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL CHECK (status IN ('success', 'failed', 'cancelled', 'empty')),
                duration_ms INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_ai_usage_logs_created_at
                ON ai_usage_logs(created_at DESC);
            ",
        )
        .map_err(|e| format!("Failed to apply migration v14: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (14, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v14: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v14: {e}"))?;
    }

    let applied_v15: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 15)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v15: {e}"))?;

    if !applied_v15 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v15 transaction: {e}"))?;

        tx.execute_batch(
            "
            ALTER TABLE ai_usage_logs ADD COLUMN intelligence_mode TEXT NOT NULL DEFAULT 'auto';
            ALTER TABLE ai_usage_logs ADD COLUMN classify_ms INTEGER NOT NULL DEFAULT 0;
            ALTER TABLE ai_usage_logs ADD COLUMN context_ms INTEGER NOT NULL DEFAULT 0;
            ALTER TABLE ai_usage_logs ADD COLUMN ttft_ms INTEGER;
            ALTER TABLE ai_usage_logs ADD COLUMN tool_exec_ms INTEGER NOT NULL DEFAULT 0;
            ALTER TABLE ai_usage_logs ADD COLUMN retry_count INTEGER NOT NULL DEFAULT 0;
            ",
        )
        .map_err(|e| format!("Failed to apply migration v15: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (15, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v15: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v15: {e}"))?;
    }

    let applied_v16: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 16)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v16: {e}"))?;

    if !applied_v16 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v16 transaction: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS ai_operations (
                id TEXT PRIMARY KEY,
                idempotency_key TEXT NOT NULL UNIQUE,
                conversation_id TEXT,
                request_id TEXT,
                action_type TEXT NOT NULL,
                entity_type TEXT NOT NULL,
                entity_id TEXT,
                status TEXT NOT NULL,
                sync_status TEXT NOT NULL DEFAULT 'pending',
                summary TEXT NOT NULL DEFAULT '',
                error_message TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_ai_operations_entity
                ON ai_operations(entity_type, entity_id);
            ALTER TABLE ai_messages ADD COLUMN parent_message_id TEXT;
            ",
        )
        .map_err(|e| format!("Failed to apply migration v16: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (16, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v16: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v16: {e}"))?;
    }

    let applied_v17: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 17)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v17: {e}"))?;

    if !applied_v17 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v17 transaction: {e}"))?;

        tx.execute_batch(
            "
            ALTER TABLE ai_usage_logs ADD COLUMN thinking_tokens INTEGER;
            ALTER TABLE ai_usage_logs ADD COLUMN tool_call_count INTEGER NOT NULL DEFAULT 0;
            ALTER TABLE ai_usage_logs ADD COLUMN failure_reason TEXT;
            ",
        )
        .map_err(|e| format!("Failed to apply migration v17: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (17, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v17: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v17: {e}"))?;
    }

    let applied_v18: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 18)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v18: {e}"))?;

    if !applied_v18 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v18 transaction: {e}"))?;

        tx.execute_batch(
            "
            ALTER TABLE calendar_events ADD COLUMN event_kind TEXT NOT NULL DEFAULT 'single';
            ALTER TABLE calendar_events ADD COLUMN availability TEXT NOT NULL DEFAULT 'busy';
            ",
        )
        .map_err(|e| format!("Failed to apply migration v18: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (18, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v18: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v18: {e}"))?;
    }

    let applied_v19: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 19)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v19: {e}"))?;

    if !applied_v19 {
        conn.execute_batch("PRAGMA foreign_keys = OFF;")
            .map_err(|e| format!("Failed to disable foreign keys for migration v19: {e}"))?;

        let migration_result = (|| -> Result<(), String> {
            let tx = conn
                .unchecked_transaction()
                .map_err(|e| format!("Failed to begin migration v19 transaction: {e}"))?;

            tx.execute_batch(
                "
                CREATE TABLE calendar_events_new (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    start_at TEXT NOT NULL,
                    end_at TEXT,
                    location TEXT NOT NULL DEFAULT '',
                    event_type TEXT NOT NULL DEFAULT 'meeting' CHECK (event_type IN ('meeting', 'lecture', 'focus', 'reminder', 'vacation', 'leave', 'travel', 'exam', 'availability')),
                    project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    external_id TEXT,
                    external_calendar_id TEXT,
                    etag TEXT,
                    remote_updated_at TEXT,
                    all_day INTEGER NOT NULL DEFAULT 0,
                    timezone TEXT,
                    sync_state TEXT NOT NULL DEFAULT 'local_only',
                    deleted_at TEXT,
                    recurrence_rule TEXT,
                    event_kind TEXT NOT NULL DEFAULT 'single' CHECK (event_kind IN ('single', 'duration')),
                    availability TEXT NOT NULL DEFAULT 'busy' CHECK (availability IN ('busy', 'free', 'out_of_office'))
                );

                INSERT INTO calendar_events_new (
                    id, title, description, start_at, end_at, location, event_type,
                    project_id, created_at, updated_at, external_id, external_calendar_id,
                    etag, remote_updated_at, all_day, timezone, sync_state, deleted_at,
                    recurrence_rule, event_kind, availability
                )
                SELECT
                    id, title, description, start_at, end_at, location, event_type,
                    project_id, created_at, updated_at, external_id, external_calendar_id,
                    etag, remote_updated_at, all_day, timezone, sync_state, deleted_at,
                    recurrence_rule, event_kind, availability
                FROM calendar_events;

                DROP TABLE calendar_events;
                ALTER TABLE calendar_events_new RENAME TO calendar_events;

                CREATE INDEX IF NOT EXISTS idx_events_start_at ON calendar_events(start_at);
                CREATE UNIQUE INDEX IF NOT EXISTS idx_events_external
                    ON calendar_events(external_calendar_id, external_id)
                    WHERE external_id IS NOT NULL;
                ",
            )
            .map_err(|e| format!("Failed to apply migration v19: {e}"))?;

            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (19, ?1)",
                params![Utc::now().to_rfc3339()],
            )
            .map_err(|e| format!("Failed to record migration v19: {e}"))?;

            tx.commit()
                .map_err(|e| format!("Failed to commit migration v19: {e}"))?;
            Ok(())
        })();

        let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
        migration_result?;
    }

    let applied_v20: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 20)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v20: {e}"))?;

    if !applied_v20 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to begin migration v20 transaction: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS memories (
                id TEXT PRIMARY KEY,
                category TEXT NOT NULL CHECK (category IN ('personal', 'people', 'business', 'client', 'project', 'date', 'preference', 'plan')),
                subject TEXT NOT NULL,
                fact TEXT NOT NULL,
                source_type TEXT NOT NULL CHECK (source_type IN ('conversation', 'note', 'profile', 'manual')),
                source_id TEXT,
                source_label TEXT NOT NULL DEFAULT '',
                source_available INTEGER NOT NULL DEFAULT 1,
                confidence TEXT NOT NULL DEFAULT 'verified' CHECK (confidence IN ('verified', 'suggested', 'conflict')),
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_memories_subject ON memories(LOWER(subject));
            CREATE INDEX IF NOT EXISTS idx_memories_category ON memories(category);
            CREATE INDEX IF NOT EXISTS idx_memories_source_id ON memories(source_id);

            CREATE TABLE IF NOT EXISTS memory_entities (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                entity_type TEXT NOT NULL CHECK (entity_type IN ('person', 'business', 'client', 'project', 'place', 'concept')),
                summary TEXT NOT NULL DEFAULT '',
                attributes_json TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE UNIQUE INDEX IF NOT EXISTS idx_memory_entities_name ON memory_entities(LOWER(name));

            CREATE TABLE IF NOT EXISTS memory_relations (
                id TEXT PRIMARY KEY,
                from_entity_id TEXT NOT NULL REFERENCES memory_entities(id) ON DELETE CASCADE,
                relation TEXT NOT NULL,
                to_entity_id TEXT NOT NULL REFERENCES memory_entities(id) ON DELETE CASCADE,
                source_type TEXT NOT NULL DEFAULT 'manual',
                source_id TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS memory_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                auto_suggest INTEGER NOT NULL DEFAULT 1,
                updated_at TEXT NOT NULL
            );
            INSERT OR IGNORE INTO memory_settings (id, auto_suggest, updated_at)
                VALUES (1, 1, datetime('now'));
            ",
        )
        .map_err(|e| format!("Failed to apply migration v20: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (20, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v20: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v20: {e}"))?;
    }

    let applied_v21: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 21)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v21: {e}"))?;

    if !applied_v21 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to start migration v21: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS finance_accounts (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                account_type TEXT NOT NULL DEFAULT 'bank',
                currency TEXT NOT NULL DEFAULT 'AED',
                balance REAL NOT NULL DEFAULT 0,
                entity TEXT NOT NULL DEFAULT 'Personal',
                notes TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS finance_transactions (
                id TEXT PRIMARY KEY,
                account_id TEXT REFERENCES finance_accounts(id) ON DELETE SET NULL,
                tx_type TEXT NOT NULL,
                amount REAL NOT NULL,
                currency TEXT NOT NULL DEFAULT 'AED',
                category TEXT NOT NULL DEFAULT 'General',
                description TEXT NOT NULL,
                entity TEXT NOT NULL DEFAULT 'Personal',
                tx_date TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'completed',
                is_recurring INTEGER NOT NULL DEFAULT 0,
                recurring_interval TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_fin_tx_date ON finance_transactions(tx_date DESC);
            CREATE INDEX IF NOT EXISTS idx_fin_tx_entity ON finance_transactions(entity);
            CREATE INDEX IF NOT EXISTS idx_fin_tx_status ON finance_transactions(status);

            CREATE TABLE IF NOT EXISTS finance_loans (
                id TEXT PRIMARY KEY,
                direction TEXT NOT NULL DEFAULT 'owed_by_me',
                counterparty TEXT NOT NULL,
                principal_amount REAL NOT NULL,
                remaining_amount REAL NOT NULL,
                currency TEXT NOT NULL DEFAULT 'AED',
                due_date TEXT,
                entity TEXT NOT NULL DEFAULT 'Personal',
                status TEXT NOT NULL DEFAULT 'active',
                notes TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS finance_budgets (
                id TEXT PRIMARY KEY,
                category TEXT NOT NULL,
                currency TEXT NOT NULL DEFAULT 'AED',
                monthly_limit REAL NOT NULL,
                entity TEXT NOT NULL DEFAULT 'Personal',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                UNIQUE(category, currency, entity)
            );
            ",
        )
        .map_err(|e| format!("Failed to apply migration v21: {e}"))?;

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (21, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v21: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v21: {e}"))?;
    }

    let applied_v22: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 22)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check migration v22: {e}"))?;

    if !applied_v22 {
        let tx = conn
            .unchecked_transaction()
            .map_err(|e| format!("Failed to start migration v22: {e}"))?;

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS finance_recurring_rules (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                amount REAL NOT NULL,
                currency TEXT NOT NULL DEFAULT 'AED',
                category TEXT NOT NULL DEFAULT 'General',
                entity TEXT NOT NULL DEFAULT 'Personal',
                frequency TEXT NOT NULL DEFAULT 'monthly',
                custom_interval_days INTEGER,
                due_day INTEGER NOT NULL DEFAULT 1,
                start_date TEXT NOT NULL,
                end_date TEXT,
                account_id TEXT REFERENCES finance_accounts(id) ON DELETE SET NULL,
                status TEXT NOT NULL DEFAULT 'active',
                reminder_days_before INTEGER NOT NULL DEFAULT 3,
                notes TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS finance_bill_occurrences (
                id TEXT PRIMARY KEY,
                rule_id TEXT REFERENCES finance_recurring_rules(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                amount REAL NOT NULL,
                currency TEXT NOT NULL DEFAULT 'AED',
                category TEXT NOT NULL DEFAULT 'General',
                entity TEXT NOT NULL DEFAULT 'Personal',
                due_date TEXT NOT NULL,
                frequency TEXT NOT NULL DEFAULT 'monthly',
                status TEXT NOT NULL DEFAULT 'unpaid',
                paid_date TEXT,
                paid_account_id TEXT REFERENCES finance_accounts(id) ON DELETE SET NULL,
                linked_tx_id TEXT REFERENCES finance_transactions(id) ON DELETE SET NULL,
                exchange_rate_at_payment REAL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                UNIQUE(rule_id, due_date)
            );
            CREATE INDEX IF NOT EXISTS idx_fin_bill_due ON finance_bill_occurrences(due_date ASC);
            CREATE INDEX IF NOT EXISTS idx_fin_bill_status ON finance_bill_occurrences(status);

            CREATE TABLE IF NOT EXISTS finance_exchange_rates (
                pair TEXT PRIMARY KEY,
                rate REAL NOT NULL,
                inverse_rate REAL NOT NULL,
                provider TEXT NOT NULL,
                fetched_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS finance_fx_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                base_currency TEXT NOT NULL DEFAULT 'AED',
                secondary_currency TEXT NOT NULL DEFAULT 'INR',
                display_currency TEXT NOT NULL DEFAULT 'AED',
                api_url TEXT NOT NULL DEFAULT 'https://open.er-api.com/v6/latest/AED',
                updated_at TEXT NOT NULL
            );
            INSERT OR IGNORE INTO finance_fx_settings (id, base_currency, secondary_currency, display_currency, api_url, updated_at)
                VALUES (1, 'AED', 'INR', 'AED', 'https://open.er-api.com/v6/latest/AED', datetime('now'));
            ",
        )
        .map_err(|e| format!("Failed to apply migration v22: {e}"))?;

        let has_fx_col: bool = tx
            .prepare("PRAGMA table_info(finance_transactions)")
            .and_then(|mut stmt| {
                let cols = stmt.query_map([], |row| row.get::<_, String>(1))?;
                let mut found = false;
                for c in cols.flatten() {
                    if c == "exchange_rate_used" {
                        found = true;
                        break;
                    }
                }
                Ok(found)
            })
            .unwrap_or(false);
        if !has_fx_col {
            let _ = tx.execute(
                "ALTER TABLE finance_transactions ADD COLUMN exchange_rate_used REAL",
                [],
            );
        }

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (22, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| format!("Failed to record migration v22: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Failed to commit migration v22: {e}"))?;
    }

    Ok(())
}

fn seed_if_empty(conn: &Connection) -> Result<(), String> {
    let existing_count: i64 = conn
        .query_row(
            "SELECT (SELECT COUNT(*) FROM projects) + (SELECT COUNT(*) FROM tasks) + (SELECT COUNT(*) FROM calendar_events) + (SELECT COUNT(*) FROM notes)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check seed state: {e}"))?;

    if existing_count > 0 {
        return Ok(());
    }

    let now = Utc::now();
    let now_iso = now.to_rfc3339();
    let today = Local::now().date_naive();
    let today_17 = today
        .and_hms_opt(17, 0, 0)
        .map(|dt| dt.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_else(|| now_iso.clone());
    let today_1830 = today
        .and_hms_opt(18, 30, 0)
        .map(|dt| dt.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_else(|| now_iso.clone());
    let tomorrow_12 = (today + Duration::days(1))
        .and_hms_opt(12, 0, 0)
        .map(|dt| dt.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_else(|| now_iso.clone());

    let event_1030 = today
        .and_hms_opt(10, 30, 0)
        .map(|dt| dt.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_else(|| now_iso.clone());
    let event_1400 = today
        .and_hms_opt(14, 0, 0)
        .map(|dt| dt.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_else(|| now_iso.clone());
    let event_1630 = today
        .and_hms_opt(16, 30, 0)
        .map(|dt| dt.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_else(|| now_iso.clone());

    // Seed Projects
    let projects = [
        ("proj-nexus", "NEXUS OS", "Personal AI operating system & productivity command centre", "Milestone 2 • Core System", "Active", "high", "#A9BCE1"),
        ("proj-portal", "Client Portal v2", "Client-facing deliverables and billing portal", "Design Handoff", "Active", "normal", "#FFDA66"),
        ("proj-capstone", "Capstone Research", "Undergraduate systems research thesis", "Literature Synthesis", "Planning", "high", "#8CE0C5"),
        ("proj-automation", "Automation Kit", "Local workflow scripts and templates", "Spec & Architecture", "On Hold", "low", "#C7A9E1"),
        ("proj-portfolio", "Portfolio Refresh", "Personal website redesign", "Shipped", "Completed", "normal", "#A9BCE1"),
        ("proj-tax", "Q1 Tax Summary", "Quarterly financial reconciliation", "Filed", "Completed", "normal", "#FFDA66"),
    ];

    for (id, name, desc, phase, status, priority, color) in projects {
        conn.execute(
            "INSERT INTO projects (id, name, description, phase, status, priority, color, archived, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?8)",
            params![id, name, desc, phase, status, priority, color, now_iso],
        )
        .map_err(|e| format!("Failed to seed project {name}: {e}"))?;
    }

    // Seed Tasks
    let tasks: [(&str, Option<&str>, &str, &str, &str, &str, Option<&str>, Option<&str>); 8] = [
        ("task-1", Some("proj-capstone"), "OS Lab 4 — Virtual Memory Report", "University", "high", "pending", Some(&today_17), None),
        ("task-2", Some("proj-portal"), "Q2 Retainer Scope & Pricing Deck", "Business", "high", "pending", Some(&today_1830), None),
        ("task-3", Some("proj-nexus"), "NEXUS SQLite Persistence Layer", "NEXUS", "normal", "pending", Some(&tomorrow_12), None),
        ("task-4", None, "Prepare Weekly Review", "Personal", "normal", "pending", Some(&tomorrow_12), None),
        ("task-5", Some("proj-capstone"), "Linear Algebra Set 6", "University", "normal", "completed", None, Some(&now_iso)),
        ("task-6", Some("proj-nexus"), "Export Figma CSS Tokens", "NEXUS", "normal", "completed", None, Some(&now_iso)),
        ("task-7", Some("proj-tax"), "Sync March Invoices", "Business", "normal", "completed", None, Some(&now_iso)),
        ("task-8", None, "Organize Course Syllabi", "University", "low", "completed", None, Some(&now_iso)),
    ];

    for (id, proj_id, title, category, priority, status, due_at, completed_at) in tasks {
        conn.execute(
            "INSERT INTO tasks (id, project_id, title, description, category, priority, status, due_at, completed_at, created_at, updated_at) VALUES (?1, ?2, ?3, '', ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![id, proj_id, title, category, priority, status, due_at, completed_at, now_iso],
        )
        .map_err(|e| format!("Failed to seed task {title}: {e}"))?;
    }

    // Seed Calendar Events
    let events = [
        ("evt-1", "Distributed Systems Lecture", "Hall B • Notes linked", &event_1030, "Hall B", "lecture", Some("proj-capstone")),
        ("evt-2", "Product & Design Sync", "Google Meet • 30m", &event_1400, "Google Meet", "meeting", Some("proj-nexus")),
        ("evt-3", "Client Milestone Review", "Zoom • 45m", &event_1630, "Zoom", "meeting", Some("proj-portal")),
    ];

    for (id, title, desc, start_at, loc, ev_type, proj_id) in events {
        conn.execute(
            "INSERT INTO calendar_events (id, title, description, start_at, location, event_type, project_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![id, title, desc, start_at, loc, ev_type, proj_id, now_iso],
        )
        .map_err(|e| format!("Failed to seed event {title}: {e}"))?;
    }

    // Seed Notes
    let notes = [
        ("note-1", "NEXUS Architecture Notes", "SQLite persistence via rusqlite, Tauri 2 IPC commands, and future Ollama + Qwen3 4B local inference.", "NEXUS", 1, Some("proj-nexus")),
        ("note-2", "OS Lab 4 Paging Checklist", "Compare FIFO, LRU, and Clock page replacement algorithms on trace datasets.", "University", 0, Some("proj-capstone")),
        ("note-3", "Q2 Client Sync Talking Points", "Confirm milestone deliverables, timeline buffer, and design handoff sign-off.", "Business", 0, Some("proj-portal")),
    ];

    for (id, title, content, folder, pinned, proj_id) in notes {
        conn.execute(
            "INSERT INTO notes (id, title, content, folder, pinned, project_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![id, title, content, folder, pinned, proj_id, now_iso],
        )
        .map_err(|e| format!("Failed to seed note {title}: {e}"))?;
    }

    // Seed Activity Log
    let activities = [
        ("act-1", "Updated", "project", "NEXUS UI Design Tokens"),
        ("act-2", "Completed", "task", "Linear Algebra Problem Set 6"),
        ("act-3", "Archived", "project", "March Invoice Receipts"),
    ];

    for (id, action, etype, etitle) in activities {
        conn.execute(
            "INSERT INTO activity_log (id, action, entity_type, entity_title, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, action, etype, etitle, now_iso],
        )
        .map_err(|e| format!("Failed to seed activity {etitle}: {e}"))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        CreateEventInput, CreateMilestoneInput, CreateNoteInput, CreateProjectInput,
        CreateTaskInput, UpdateTaskInput,
    };

    #[test]
    fn test_migrations_and_foreign_key_cascade_and_set_null() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        // Idempotent second run
        run_migrations(&conn).expect("idempotent migrations");

        // Verify PRAGMA foreign_keys = 1
        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .expect("pragma");
        assert_eq!(fk, 1);

        let proj = repository::create_project(
            &conn,
            CreateProjectInput {
                name: "Test Project".into(),
                description: Some("Desc".into()),
                phase: None,
                status: None,
                priority: Some("high".into()),
                start_date: Some("2026-12-01".into()),
                target_deadline: Some("2026-12-30".into()),
                color: None,
            },
        )
        .expect("create_project");

        // Invalid date range must be rejected
        let bad_dates = repository::create_project(
            &conn,
            CreateProjectInput {
                name: "Bad Dates Project".into(),
                description: None,
                phase: None,
                status: None,
                priority: None,
                start_date: Some("2026-12-30".into()),
                target_deadline: Some("2026-12-01".into()),
                color: None,
            },
        );
        assert!(bad_dates.is_err());

        let m1 = repository::create_milestone(
            &conn,
            CreateMilestoneInput {
                project_id: proj.id.clone(),
                title: "Alpha Milestone".into(),
                due_at: None,
                sort_order: None,
            },
        )
        .expect("create_milestone 1");

        let m2 = repository::create_milestone(
            &conn,
            CreateMilestoneInput {
                project_id: proj.id.clone(),
                title: "Beta Milestone".into(),
                due_at: None,
                sort_order: None,
            },
        )
        .expect("create_milestone 2");

        // Reorder milestones: m2 first, m1 second
        let reordered = repository::reorder_milestones(&conn, &proj.id, vec![m2.id.clone(), m1.id.clone()])
            .expect("reorder_milestones");
        assert_eq!(reordered[0].id, m2.id);
        assert_eq!(reordered[1].id, m1.id);

        let milestone = m1;

        // Duplicate milestone title in same project should fail safely
        let dup_err = repository::create_milestone(
            &conn,
            CreateMilestoneInput {
                project_id: proj.id.clone(),
                title: "alpha milestone".into(),
                due_at: None,
                sort_order: None,
            },
        );
        assert!(dup_err.is_err());

        let task = repository::create_task(
            &conn,
            CreateTaskInput {
                project_id: Some(proj.id.clone()),
                title: "Linked Task".into(),
                description: None,
                category: None,
                priority: Some("high".into()),
                due_at: None,
            },
        )
        .expect("create_task");

        // Complete and reopen task -> verify activity log records Completed and Reopened
        repository::update_task(
            &conn,
            UpdateTaskInput {
                id: task.id.clone(),
                project_id: None,
                title: None,
                description: None,
                category: None,
                priority: None,
                status: Some("completed".into()),
                due_at: None,
            },
        )
        .expect("complete task");

        repository::update_task(
            &conn,
            UpdateTaskInput {
                id: task.id.clone(),
                project_id: None,
                title: None,
                description: None,
                category: None,
                priority: None,
                status: Some("pending".into()),
                due_at: None,
            },
        )
        .expect("reopen task");

        let activity = repository::list_activity(&conn, 10).expect("list_activity");
        assert!(activity.iter().any(|a| a.action == "Completed" && a.entity_title == "Linked Task"));
        assert!(activity.iter().any(|a| a.action == "Reopened" && a.entity_title == "Linked Task"));

        // Deleting project:
        // 1) ON DELETE SET NULL on tasks
        // 2) ON DELETE CASCADE on project_milestones
        repository::delete_project(&conn, &proj.id).expect("delete_project");

        let tasks = repository::list_tasks(&conn).expect("list_tasks");
        let found = tasks.into_iter().find(|t| t.id == task.id).expect("task remains");
        assert_eq!(found.project_id, None);

        let milestones = repository::list_milestones(&conn, Some(&proj.id)).expect("list_milestones");
        assert!(milestones.is_empty(), "milestones must cascade delete with project");
        assert_ne!(milestone.id, "");
    }

    #[test]
    fn test_v1_to_v2_backup_and_data_preservation() {
        let temp_dir = std::env::temp_dir().join(format!("nexus_mig_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).expect("create temp dir");
        let db_path = temp_dir.join("nexus.db");

        // Simulate an existing v1 database with user data
        {
            let conn = Connection::open(&db_path).expect("create v1 db");
            conn.execute_batch(
                "
                CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
                CREATE TABLE projects (id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT NOT NULL DEFAULT '', phase TEXT NOT NULL DEFAULT 'Active', status TEXT NOT NULL DEFAULT 'pending', created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
                CREATE TABLE tasks (id TEXT PRIMARY KEY, project_id TEXT REFERENCES projects(id) ON DELETE SET NULL, title TEXT NOT NULL, description TEXT NOT NULL DEFAULT '', category TEXT NOT NULL DEFAULT 'Personal', priority TEXT NOT NULL DEFAULT 'normal', status TEXT NOT NULL DEFAULT 'pending', due_at TEXT, completed_at TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
                CREATE TABLE calendar_events (id TEXT PRIMARY KEY, title TEXT NOT NULL, description TEXT NOT NULL DEFAULT '', start_at TEXT NOT NULL, end_at TEXT, location TEXT NOT NULL DEFAULT '', event_type TEXT NOT NULL DEFAULT 'meeting', project_id TEXT REFERENCES projects(id) ON DELETE SET NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
                CREATE TABLE notes (id TEXT PRIMARY KEY, title TEXT NOT NULL, content TEXT NOT NULL DEFAULT '', folder TEXT NOT NULL DEFAULT 'General', pinned INTEGER NOT NULL DEFAULT 0, project_id TEXT REFERENCES projects(id) ON DELETE SET NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
                CREATE TABLE activity_log (id TEXT PRIMARY KEY, action TEXT NOT NULL, entity_type TEXT NOT NULL, entity_title TEXT NOT NULL, created_at TEXT NOT NULL);
                INSERT INTO schema_migrations (version, applied_at) VALUES (1, '2026-01-01T00:00:00Z');
                INSERT INTO projects (id, name, description, phase, status, created_at, updated_at) VALUES ('p-v1', 'Existing V1 Project', '', 'Active', 'pending', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                ",
            )
            .expect("seed v1");
        }

        // Open with init_database -> should create backup and migrate to v3 preserving p-v1
        let conn2 = init_database(&db_path).expect("upgrade to v3");
        assert!(temp_dir.join("nexus.db.bak-v1").exists(), "backup must exist");
        assert_eq!(get_current_schema_version(&conn2).expect("ver"), LATEST_SCHEMA_VERSION);

        let projects = repository::list_projects(&conn2).expect("list_projects");
        assert!(projects.iter().any(|p| p.id == "p-v1" && p.name == "Existing V1 Project" && p.status == "Active"));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_disk_persistence_across_reopen() {
        let temp_dir = std::env::temp_dir().join(format!("nexus_test_{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("nexus.db");

        {
            let conn = init_database(&db_path).expect("open db");
            repository::create_note(
                &conn,
                CreateNoteInput {
                    title: "Persisted Note".into(),
                    content: Some("Saved to SQLite".into()),
                    folder: Some("General".into()),
                    pinned: Some(true),
                    project_id: None,
                },
            )
            .expect("create_note");

            repository::create_event(
                &conn,
                CreateEventInput {
                    title: "Persisted Meeting".into(),
                    description: None,
                    start_at: "2026-12-16T15:00:00".into(),
                    end_at: None,
                    location: Some("Office".into()),
                    event_type: Some("meeting".into()),
                    event_kind: None,
                    availability: None,
                    all_day: None,
                    project_id: None,
                },
            )
            .expect("create_event");
        }

        // Reopen database from disk
        let conn2 = init_database(&db_path).expect("reopen db");
        let notes = repository::list_notes(&conn2).expect("list_notes");
        assert!(notes.iter().any(|n| n.title == "Persisted Note" && n.pinned));

        let events = repository::list_events(&conn2).expect("list_events");
        assert!(events.iter().any(|e| e.title == "Persisted Meeting"));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_task_validation_in_progress_and_project_progress() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        // Empty title rejected
        assert!(repository::create_task(
            &conn,
            CreateTaskInput {
                project_id: None,
                title: "   ".into(),
                description: None,
                category: None,
                priority: None,
                due_at: None,
            }
        ).is_err());

        // Invalid priority rejected
        assert!(repository::create_task(
            &conn,
            CreateTaskInput {
                project_id: None,
                title: "Valid".into(),
                description: None,
                category: None,
                priority: Some("urgent".into()),
                due_at: None,
            }
        ).is_err());

        let proj = repository::create_project(
            &conn,
            CreateProjectInput {
                name: "Task Progress Project".into(),
                description: None,
                phase: None,
                status: None,
                priority: None,
                start_date: None,
                target_deadline: None,
                color: None,
            },
        )
        .expect("create_project");

        let t1 = repository::create_task(
            &conn,
            CreateTaskInput {
                project_id: Some(proj.id.clone()),
                title: "Task One".into(),
                description: None,
                category: Some("NEXUS".into()),
                priority: Some("high".into()),
                due_at: None,
            },
        )
        .expect("create t1");

        let _t2 = repository::create_task(
            &conn,
            CreateTaskInput {
                project_id: Some(proj.id.clone()),
                title: "Task Two".into(),
                description: None,
                category: Some("NEXUS".into()),
                priority: Some("normal".into()),
                due_at: None,
            },
        )
        .expect("create t2");

        // Move t1 to in_progress -> project progress still 0%, activity logs Started
        let t1_prog = repository::update_task(
            &conn,
            UpdateTaskInput {
                id: t1.id.clone(),
                project_id: None,
                title: None,
                description: None,
                category: None,
                priority: None,
                status: Some("in_progress".into()),
                due_at: None,
            },
        )
        .expect("in_progress");
        assert_eq!(t1_prog.status, "in_progress");

        // Complete t1 -> project progress becomes 50% (1 of 2 tasks)
        repository::update_task(
            &conn,
            UpdateTaskInput {
                id: t1.id.clone(),
                project_id: None,
                title: None,
                description: None,
                category: None,
                priority: None,
                status: Some("completed".into()),
                due_at: None,
            },
        )
        .expect("complete t1");

        let updated_proj = repository::get_project(&conn, &proj.id).expect("get_project");
        assert_eq!(updated_proj.total_tasks, 2);
        assert_eq!(updated_proj.completed_tasks, 1);
        assert_eq!(updated_proj.progress, 50);

        let activity = repository::list_activity(&conn, 10).expect("list_activity");
        assert!(activity.iter().any(|a| a.action == "Started" && a.entity_title == "Task One"));
    }

    #[test]
    fn test_notes_crud_pinning_folders_and_project_link() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        // Empty title rejected
        assert!(repository::create_note(
            &conn,
            CreateNoteInput {
                title: "  ".into(),
                content: None,
                folder: None,
                pinned: None,
                project_id: None,
            }
        ).is_err());

        // Invalid project_id rejected
        assert!(repository::create_note(
            &conn,
            CreateNoteInput {
                title: "Bad Project Note".into(),
                content: None,
                folder: None,
                pinned: None,
                project_id: Some("proj-nonexistent".into()),
            }
        ).is_err());

        let proj = repository::create_project(
            &conn,
            CreateProjectInput {
                name: "Notes Linked Project".into(),
                description: None,
                phase: None,
                status: None,
                priority: None,
                start_date: None,
                target_deadline: None,
                color: None,
            },
        )
        .expect("create_project");

        let n1 = repository::create_note(
            &conn,
            CreateNoteInput {
                title: "Unpinned Note".into(),
                content: Some("Body 1".into()),
                folder: Some("Research".into()),
                pinned: Some(false),
                project_id: Some(proj.id.clone()),
            },
        )
        .expect("create n1");

        // Pin n1 -> should move to top and log Pinned
        let pinned_n1 = repository::update_note(
            &conn,
            crate::models::UpdateNoteInput {
                id: n1.id.clone(),
                title: None,
                content: None,
                folder: None,
                pinned: Some(true),
                project_id: None,
            },
        )
        .expect("pin n1");
        assert!(pinned_n1.pinned);
        assert_eq!(pinned_n1.folder, "Research");
        assert_eq!(pinned_n1.project_id.as_deref(), Some(proj.id.as_str()));

        let all_notes = repository::list_notes(&conn).expect("list_notes");
        assert_eq!(all_notes[0].id, n1.id);

        let activity = repository::list_activity(&conn, 10).expect("list_activity");
        assert!(activity.iter().any(|a| a.action == "Pinned" && a.entity_title == "Unpinned Note"));

        repository::delete_note(&conn, &n1.id).expect("delete_note");
        assert!(repository::get_note(&conn, &n1.id).is_err());
    }

    #[test]
    fn test_calendar_events_crud_validation_and_project_fk() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        // Empty title rejected
        assert!(repository::create_event(
            &conn,
            CreateEventInput {
                title: "  ".into(),
                description: None,
                start_at: "2026-12-16T10:00:00".into(),
                end_at: None,
                location: None,
                event_type: None,
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            }
        ).is_err());

        // End time before start time rejected
        assert!(repository::create_event(
            &conn,
            CreateEventInput {
                title: "Bad Time Event".into(),
                description: None,
                start_at: "2026-12-16T15:00:00".into(),
                end_at: Some("2026-12-16T14:00:00".into()),
                location: None,
                event_type: None,
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            }
        ).is_err());

        // Invalid project_id rejected
        assert!(repository::create_event(
            &conn,
            CreateEventInput {
                title: "Bad Project Event".into(),
                description: None,
                start_at: "2026-12-16T10:00:00".into(),
                end_at: None,
                location: None,
                event_type: None,
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: Some("proj-missing".into()),
            }
        ).is_err());

        let proj = repository::create_project(
            &conn,
            CreateProjectInput {
                name: "Calendar Linked Project".into(),
                description: None,
                phase: None,
                status: None,
                priority: None,
                start_date: None,
                target_deadline: None,
                color: None,
            },
        )
        .expect("create_project");

        let evt = repository::create_event(
            &conn,
            CreateEventInput {
                title: "Sprint Review".into(),
                description: Some("Milestone demo".into()),
                start_at: "2026-12-16T14:00:00".into(),
                end_at: Some("2026-12-16T15:00:00".into()),
                location: Some("Zoom".into()),
                event_type: Some("meeting".into()),
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: Some(proj.id.clone()),
            },
        )
        .expect("create_event");

        assert_eq!(evt.project_id.as_deref(), Some(proj.id.as_str()));

        // Deleting project sets event.project_id = NULL via ON DELETE SET NULL
        repository::delete_project(&conn, &proj.id).expect("delete_project");
        let refreshed = repository::get_event(&conn, &evt.id).expect("get_event");
        assert_eq!(refreshed.project_id, None);

        repository::delete_event(&conn, &evt.id).expect("delete_event");
        assert!(repository::get_event(&conn, &evt.id).is_err());
    }

    #[test]
    fn test_ai_conversation_persistence_and_context_engine() {
        let temp_dir = std::env::temp_dir().join(format!("nexus_ai_{}", uuid::Uuid::new_v4()));
        let db_path = temp_dir.join("nexus.db");
        let conv_id: String;

        {
            let conn = init_database(&db_path).expect("init db");
            let conv = repository::create_ai_conversation(&conn, Some("Morning Check-in"), Some("qwen3:4b"))
                .expect("create conv");
            conv_id = conv.id.clone();

            repository::append_ai_message(&conn, &conv.id, "user", "What is due today?", None)
                .expect("append user msg");
            repository::append_ai_message(&conn, &conv.id, "assistant", "You have OS Lab 4 due.", Some("qwen3:4b"))
                .expect("append assistant msg");

            // Context engine test
            let snapshot = crate::ai::context::build_context_snapshot(&conn).expect("context");
            assert!(snapshot.contains("<nexus_context_data>"));
            assert!(snapshot.contains("Active Projects:"));
            assert!(snapshot.contains("Pending Tasks:"));
            assert!(snapshot.contains("</nexus_context_data>"));
        }

        // Reopen DB from disk -> conversation & messages persist
        let conn2 = init_database(&db_path).expect("reopen db");
        let convs = repository::list_ai_conversations(&conn2).expect("list convs");
        assert!(convs.iter().any(|c| c.id == conv_id && c.title == "Morning Check-in"));

        let msgs = repository::get_ai_messages(&conn2, &conv_id).expect("get msgs");
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].role, "user");
        assert_eq!(msgs[1].role, "assistant");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_gemini_missing_key_graceful_unavailable() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");

        rt.block_on(async {
            let client = crate::ai::gemini::GeminiClient::new("").expect("client");
            let health = client
                .check_health(crate::ai::DEFAULT_FAST_MODEL, crate::ai::DEFAULT_DEEP_MODEL)
                .await;
            assert!(!health.reachable);
            assert!(!health.model_available);
            assert!(!health.api_key_configured);
            assert!(health.error.is_some());
        });
    }

    #[test]
    fn test_typed_tool_registry_and_approval_lifecycle() {
        use crate::ai::tools::{ToolExecutionOutcome, dispatch_tool_call};
        use serde_json::json;

        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        let conv = repository::create_ai_conversation(&conn, Some("Tool Test"), None)
            .expect("create conv");

        // 1. Read-only tool returns real SQLite data
        let read_out = dispatch_tool_call(&conn, &conv.id, "list_tasks", json!({}))
            .expect("list_tasks tool");
        match read_out {
            ToolExecutionOutcome::ReadOnlyResult(json_str) => {
                assert!(json_str.contains("OS Lab 4"));
            }
            _ => panic!("Expected ReadOnlyResult"),
        }

        // 2. Unregistered tool rejected
        assert!(dispatch_tool_call(&conn, &conv.id, "execute_shell", json!({})).is_err());

        // 3. Invalid proposal payload rejected (empty title)
        assert!(
            dispatch_tool_call(&conn, &conv.id, "propose_create_task", json!({ "title": "  " }))
                .is_err()
        );

        // 4. Valid proposal created as pending, does NOT mutate tasks yet
        let before_count = repository::list_tasks(&conn).expect("tasks").len();
        let prop_out = dispatch_tool_call(
            &conn,
            &conv.id,
            "propose_create_task",
            json!({
                "title": "AI Proposed Task",
                "priority": "high",
                "category": "NEXUS"
            }),
        )
        .expect("propose_create_task");

        let created_prop = match prop_out {
            ToolExecutionOutcome::ProposalCreated(p) => p,
            _ => panic!("Expected ProposalCreated"),
        };
        assert_eq!(created_prop.status, "pending");
        assert_eq!(repository::list_tasks(&conn).expect("tasks").len(), before_count);

        // 5. Approve executes exactly once
        let executed = repository::approve_ai_proposal(&conn, &created_prop.id)
            .expect("approve_ai_proposal");
        assert_eq!(executed.status, "executed");
        assert!(executed.resolved_at.is_some());
        assert_eq!(repository::list_tasks(&conn).expect("tasks").len(), before_count + 1);

        // 6. Duplicate approval is rejected and does NOT execute twice
        assert!(repository::approve_ai_proposal(&conn, &created_prop.id).is_err());
        assert_eq!(repository::list_tasks(&conn).expect("tasks").len(), before_count + 1);

        // 7. Rejected proposal never mutates data
        let reject_prop = match dispatch_tool_call(
            &conn,
            &conv.id,
            "propose_create_note",
            json!({ "title": "Rejected Note", "content": "Should not save" }),
        )
        .expect("propose_create_note")
        {
            ToolExecutionOutcome::ProposalCreated(p) => p,
            _ => panic!("Expected ProposalCreated"),
        };
        let notes_before = repository::list_notes(&conn).expect("notes").len();
        let rejected = repository::reject_ai_proposal(&conn, &reject_prop.id).expect("reject");
        assert_eq!(rejected.status, "rejected");
        assert_eq!(repository::list_notes(&conn).expect("notes").len(), notes_before);

        // 8. Stale / failed execution at approval time records status = failed safely
        let temp_task = repository::create_task(
            &conn,
            CreateTaskInput {
                project_id: None,
                title: "Ephemeral Task".into(),
                description: None,
                category: None,
                priority: None,
                due_at: None,
            },
        )
        .expect("create temp task");

        let stale_prop = match dispatch_tool_call(
            &conn,
            &conv.id,
            "propose_complete_task",
            json!({ "id": temp_task.id }),
        )
        .expect("propose_complete_task")
        {
            ToolExecutionOutcome::ProposalCreated(p) => p,
            _ => panic!("Expected ProposalCreated"),
        };

        // Delete the task before user clicks Approve
        repository::delete_task(&conn, &temp_task.id).expect("delete temp task");
        let failed = repository::approve_ai_proposal(&conn, &stale_prop.id)
            .expect("stale approval records failure");
        assert_eq!(failed.status, "failed");
        assert!(failed.error_message.is_some());

        // 9. Rename conversation
        let renamed = repository::rename_ai_conversation(&conn, &conv.id, "Renamed Chat")
            .expect("rename");
        assert_eq!(renamed.title, "Renamed Chat");
    }

    #[test]
    fn test_v6_sync_schema_and_google_oauth_pkce_state_safety() {
        use crate::google::oauth::{
            GoogleAuthStatus, GoogleClientConfig, build_auth_url, generate_pkce_pair,
            generate_state, validate_callback_request, verify_pkce_pair,
        };

        // 1. Verify v6 sync schema & unique external indexes
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        conn.execute(
            "INSERT INTO sync_cursors (provider, account_email, status, updated_at) VALUES ('google_calendar', 'user@example.com', 'idle', '2026-12-16T00:00:00Z')",
            [],
        )
        .expect("insert sync_cursor");

        // Duplicate external_id in same calendar must be prevented by unique index
        conn.execute(
            "INSERT INTO calendar_events (id, title, start_at, external_id, external_calendar_id, sync_state, created_at, updated_at) VALUES ('e1', 'Sync Evt', '2026-12-16T10:00:00', 'g-123', 'primary', 'synced', '2026-12-16T00:00:00Z', '2026-12-16T00:00:00Z')",
            [],
        )
        .expect("insert event 1");

        let dup_res = conn.execute(
            "INSERT INTO calendar_events (id, title, start_at, external_id, external_calendar_id, sync_state, created_at, updated_at) VALUES ('e2', 'Dup Evt', '2026-12-16T10:00:00', 'g-123', 'primary', 'synced', '2026-12-16T00:00:00Z', '2026-12-16T00:00:00Z')",
            [],
        );
        assert!(dup_res.is_err(), "unique external index must prevent duplicate imports");

        // 2. PKCE S256 generation and verification
        let (verifier, challenge) = generate_pkce_pair();
        assert!(verifier.len() >= 43);
        assert!(verify_pkce_pair(&verifier, &challenge));
        assert!(!verify_pkce_pair("wrong-verifier", &challenge));

        // 3. OAuth state & callback validation (CSRF protection)
        let state = generate_state();
        assert!(state.len() >= 32);

        let ok_code = validate_callback_request(
            &format!("/callback?code=abc123&state={state}"),
            &state,
        )
        .expect("valid callback");
        assert_eq!(ok_code, "abc123");

        // CSRF mismatch rejected
        assert!(validate_callback_request("/callback?code=abc123&state=forged", &state).is_err());

        // Access denied rejected
        assert!(
            validate_callback_request("/callback?error=access_denied&error_description=User%20denied", &state)
                .is_err()
        );

        // Missing code rejected
        assert!(validate_callback_request(&format!("/callback?state={state}"), &state).is_err());

        // 4. Auth URL contains required scopes and PKCE S256
        let cfg = GoogleClientConfig {
            client_id: "test-client-id.apps.googleusercontent.com".into(),
            client_secret: None,
            auth_uri: None,
            token_uri: None,
        };
        let auth_url = build_auth_url(&cfg, "http://127.0.0.1:54321/callback", &state, &challenge)
            .expect("build_auth_url");
        assert!(auth_url.contains("code_challenge_method=S256"));
        assert!(auth_url.contains("calendar"));
        assert!(auth_url.contains("tasks"));
        assert!(!auth_url.contains("gmail"));
        assert!(auth_url.contains("drive.file"));

        // 5. GoogleAuthStatus never serializes secrets or tokens
        let status = GoogleAuthStatus {
            connected: true,
            email: Some("user@example.com".into()),
            status: "connected".into(),
            expires_at: None,
            scopes: vec!["openid".into()],
            has_client_config: true,
            error: None,
        };
        let json = serde_json::to_string(&status).expect("serialize status");
        assert!(!json.contains("refresh_token"));
        assert!(!json.contains("access_token"));
        assert!(!json.contains("client_secret"));
    }

    #[test]
    fn test_google_calendar_sync_reconcile_conflicts_tombstones_and_payloads() {
        use crate::google::calendar::{
            GoogleEventDateTime, GoogleRemoteEvent, get_calendar_sync_status,
            reconcile_remote_events, select_google_calendar,
        };
        use crate::models::{CreateEventInput, UpdateEventInput};

        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        // 1. Select calendar
        let status = select_google_calendar(&conn, "primary", "Primary Calendar", Some("user@example.com"))
            .expect("select calendar");
        assert_eq!(status.selected_calendar_id.as_deref(), Some("primary"));

        // 2. Import timed event + all-day recurring event from mocked Google response
        let remote_items = vec![
            GoogleRemoteEvent {
                id: "g-timed-1".into(),
                status: Some("confirmed".into()),
                etag: Some("\"etag-1\"".into()),
                updated: Some("2026-12-16T05:00:00Z".into()),
                summary: Some("Team Standup".into()),
                description: Some("Daily sync".into()),
                location: Some("Google Meet".into()),
                start: Some(GoogleEventDateTime {
                    date: None,
                    date_time: Some("2026-12-17T10:00:00+04:00".into()),
                    time_zone: Some("Asia/Dubai".into()),
                }),
                end: Some(GoogleEventDateTime {
                    date: None,
                    date_time: Some("2026-12-17T10:30:00+04:00".into()),
                    time_zone: Some("Asia/Dubai".into()),
                }),
                recurrence: Some(vec!["RRULE:FREQ=DAILY;COUNT=5".into()]),
            },
            GoogleRemoteEvent {
                id: "g-allday-1".into(),
                status: Some("confirmed".into()),
                etag: Some("\"etag-2\"".into()),
                updated: Some("2026-12-16T05:00:00Z".into()),
                summary: Some("Company Holiday".into()),
                description: None,
                location: None,
                start: Some(GoogleEventDateTime {
                    date: Some("2026-12-25".into()),
                    date_time: None,
                    time_zone: None,
                }),
                end: Some(GoogleEventDateTime {
                    date: Some("2026-12-26".into()),
                    date_time: None,
                    time_zone: None,
                }),
                recurrence: None,
            },
        ];

        let (pulled, conflicts) =
            reconcile_remote_events(&conn, "primary", &remote_items).expect("reconcile 1");
        assert_eq!(pulled, 2);
        assert_eq!(conflicts, 0);

        // Re-running with same items must be idempotent (no duplicates!)
        let (pulled_again, _) =
            reconcile_remote_events(&conn, "primary", &remote_items).expect("reconcile 2");
        assert_eq!(pulled_again, 2);
        let events = repository::list_events(&conn).expect("list_events");
        assert_eq!(
            events.iter().filter(|e| e.title == "Team Standup").count(),
            1
        );
        let allday = events.iter().find(|e| e.title == "Company Holiday").unwrap();
        assert_eq!(allday.start_at, "2026-12-25");

        // 3. Concurrent local edit + remote etag change -> conflict recorded (no silent overwrite)
        let standup = events.iter().find(|e| e.title == "Team Standup").unwrap();
        repository::update_event(
            &conn,
            UpdateEventInput {
                id: standup.id.clone(),
                title: Some("Team Standup (Local Edit)".into()),
                description: None,
                start_at: None,
                end_at: None,
                location: None,
                event_type: None,
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            },
        )
        .expect("local edit");

        let mut remote_modified = remote_items[0].clone();
        remote_modified.etag = Some("\"etag-remote-v2\"".into());
        remote_modified.summary = Some("Team Standup (Remote Edit)".into());
        let (_p, confs) =
            reconcile_remote_events(&conn, "primary", &[remote_modified]).expect("reconcile conflict");
        assert_eq!(confs, 1);

        let sync_st = get_calendar_sync_status(&conn).expect("sync status");
        assert_eq!(sync_st.conflict_count, 1);
        let local_after = repository::get_event(&conn, &standup.id).unwrap();
        assert_eq!(local_after.title, "Team Standup (Local Edit)");

        // 4. Remote deletion (status = cancelled) -> soft-delete tombstone
        let cancelled = GoogleRemoteEvent {
            id: "g-allday-1".into(),
            status: Some("cancelled".into()),
            etag: Some("\"etag-del\"".into()),
            updated: None,
            summary: None,
            description: None,
            location: None,
            start: None,
            end: None,
            recurrence: None,
        };
        reconcile_remote_events(&conn, "primary", &[cancelled]).expect("remote delete");
        assert!(repository::get_event(&conn, &allday.id).is_err());

        // 5. Local soft-delete on synced event sets pending_delete tombstone
        let local_synced = repository::create_event(
            &conn,
            CreateEventInput {
                title: "Local Synced".into(),
                description: None,
                start_at: "2026-12-18T11:00:00".into(),
                end_at: None,
                location: None,
                event_type: None,
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            },
        )
        .unwrap();
        conn.execute(
            "UPDATE calendar_events SET external_id = 'g-loc-1', external_calendar_id = 'primary', sync_state = 'synced' WHERE id = ?1",
            params![local_synced.id],
        )
        .unwrap();
        repository::delete_event(&conn, &local_synced.id).expect("soft delete");
        let sync_state_after_del: String = conn
            .query_row(
                "SELECT sync_state FROM calendar_events WHERE id = ?1",
                params![local_synced.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sync_state_after_del, "pending_delete");
    }

    #[test]
    fn test_google_tasks_reconcile_preserve_local_fields_and_multiple_lists() {
        use crate::google::tasks::{
            GoogleRemoteTask, GoogleTaskListInfo, configure_task_sync_conn, load_task_sync_status,
            reconcile_remote_tasks,
        };

        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        // Configure multiple task lists
        let status = configure_task_sync_conn(
            &conn,
            Some("user@example.com"),
            true,
            vec![
                GoogleTaskListInfo {
                    id: "list-a".into(),
                    title: "Personal".into(),
                    updated: None,
                },
                GoogleTaskListInfo {
                    id: "list-b".into(),
                    title: "University".into(),
                    updated: None,
                },
            ],
        )
        .expect("configure_task_sync_conn");
        assert!(status.enabled);
        assert_eq!(status.selected_lists.len(), 2);

        let loaded = load_task_sync_status(&conn).expect("load_task_sync_status");
        assert_eq!(loaded.selected_lists.len(), 2);

        // 1. Pull remote task into list-a and verify duplicate prevention
        let remote_a = GoogleRemoteTask {
            id: "gt-1".into(),
            etag: Some("\"t-etag-1\"".into()),
            title: Some("Submit Lab Report".into()),
            updated: Some("2026-12-16T08:00:00Z".into()),
            notes: Some("Section 3".into()),
            status: Some("needsAction".into()),
            due: Some("2026-12-20T00:00:00.000Z".into()),
            completed: None,
            deleted: None,
            hidden: None,
        };
        let r1 = reconcile_remote_tasks(&conn, "list-a", &[remote_a.clone()]).expect("pull 1");
        assert_eq!(r1.pulled_count, 1);
        reconcile_remote_tasks(&conn, "list-a", &[remote_a]).expect("idempotent re-pull");

        // Same external_id in list-b is a distinct task
        let remote_b = GoogleRemoteTask {
            id: "gt-1".into(),
            etag: Some("\"t-etag-b1\"".into()),
            title: Some("University Task".into()),
            updated: Some("2026-12-16T08:00:00Z".into()),
            notes: None,
            status: Some("needsAction".into()),
            due: None,
            completed: None,
            deleted: None,
            hidden: None,
        };
        reconcile_remote_tasks(&conn, "list-b", &[remote_b]).expect("pull list-b");

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE deleted_at IS NULL AND external_id IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);

        // 2. Enrich list-a task with NEXUS-only fields + exact due time + in_progress
        let proj = repository::create_project(
            &conn,
            CreateProjectInput {
                name: "OS Course".into(),
                description: None,
                status: None,
                priority: None,
                start_date: None,
                target_deadline: None,
                color: None,
                phase: None,
            },
        )
        .unwrap();

        let task_id: String = conn
            .query_row(
                "SELECT id FROM tasks WHERE external_list_id = 'list-a' AND external_id = 'gt-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        conn.execute(
            "UPDATE tasks
             SET priority = 'high', category = 'University', project_id = ?2,
                 status = 'in_progress', due_at = '2026-12-20T16:30:00', sync_state = 'synced'
             WHERE id = ?1",
            params![task_id, proj.id],
        )
        .unwrap();

        // 3. Remote updates title while still needsAction & same date -> preserve NEXUS fields!
        let remote_updated = GoogleRemoteTask {
            id: "gt-1".into(),
            etag: Some("\"t-etag-2\"".into()),
            title: Some("Submit OS Lab Report".into()),
            updated: Some("2026-12-16T09:00:00Z".into()),
            notes: Some("Section 3 & 4".into()),
            status: Some("needsAction".into()),
            due: Some("2026-12-20T00:00:00.000Z".into()),
            completed: None,
            deleted: None,
            hidden: None,
        };
        reconcile_remote_tasks(&conn, "list-a", &[remote_updated]).expect("reconcile update");

        let preserved = repository::get_task(&conn, &task_id).expect("get_task");
        assert_eq!(preserved.title, "Submit OS Lab Report");
        assert_eq!(preserved.priority, "high");
        assert_eq!(preserved.category, "University");
        assert_eq!(preserved.project_id.as_deref(), Some(proj.id.as_str()));
        assert_eq!(preserved.status, "in_progress");
        assert_eq!(preserved.due_at.as_deref(), Some("2026-12-20T16:30:00"));

        // 4. Remote marks completed -> local becomes completed
        let remote_completed = GoogleRemoteTask {
            id: "gt-1".into(),
            etag: Some("\"t-etag-3\"".into()),
            title: Some("Submit OS Lab Report".into()),
            updated: Some("2026-12-16T10:00:00Z".into()),
            notes: Some("Section 3 & 4".into()),
            status: Some("completed".into()),
            due: Some("2026-12-20T00:00:00.000Z".into()),
            completed: Some("2026-12-16T10:00:00Z".into()),
            deleted: None,
            hidden: None,
        };
        reconcile_remote_tasks(&conn, "list-a", &[remote_completed]).expect("reconcile completed");
        let done_task = repository::get_task(&conn, &task_id).expect("get_task done");
        assert_eq!(done_task.status, "completed");
        assert!(done_task.completed_at.is_some());
    }

    #[test]
    fn test_google_tasks_conflicts_tombstones_and_resolution() {
        use crate::google::tasks::{
            GoogleRemoteTask, list_sync_conflicts_conn, reconcile_remote_tasks,
            resolve_sync_conflict_conn,
        };

        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        // 1. Seed a synced task
        let remote = GoogleRemoteTask {
            id: "gt-conf-1".into(),
            etag: Some("\"etag-1\"".into()),
            title: Some("Initial Task".into()),
            updated: Some("2026-12-16T08:00:00Z".into()),
            notes: None,
            status: Some("needsAction".into()),
            due: None,
            completed: None,
            deleted: None,
            hidden: None,
        };
        reconcile_remote_tasks(&conn, "list-1", &[remote]).unwrap();
        let task_id: String = conn
            .query_row(
                "SELECT id FROM tasks WHERE external_id = 'gt-conf-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        // 2. Local edit -> pending_push
        repository::update_task(
            &conn,
            UpdateTaskInput {
                id: task_id.clone(),
                title: Some("Local Edited Title".into()),
                description: None,
                category: None,
                priority: None,
                status: None,
                due_at: None,
                project_id: None,
            },
        )
        .unwrap();

        // 3. Concurrent remote edit -> conflict recorded, local title preserved until resolved
        let remote_conflict = GoogleRemoteTask {
            id: "gt-conf-1".into(),
            etag: Some("\"etag-2\"".into()),
            title: Some("Remote Edited Title".into()),
            updated: Some("2026-12-16T09:00:00Z".into()),
            notes: None,
            status: Some("needsAction".into()),
            due: None,
            completed: None,
            deleted: None,
            hidden: None,
        };
        let rec = reconcile_remote_tasks(&conn, "list-1", &[remote_conflict]).unwrap();
        assert_eq!(rec.conflict_count, 1);

        let conflicts = list_sync_conflicts_conn(&conn).unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].entity_type, "task");

        // Resolve with keep_remote
        resolve_sync_conflict_conn(&conn, &conflicts[0].id, "keep_remote").unwrap();
        assert!(list_sync_conflicts_conn(&conn).unwrap().is_empty());
        let resolved_task = repository::get_task(&conn, &task_id).unwrap();
        assert_eq!(resolved_task.title, "Remote Edited Title");

        // 4. Remote deletion -> soft-delete tombstone
        let remote_deleted = GoogleRemoteTask {
            id: "gt-conf-1".into(),
            etag: Some("\"etag-3\"".into()),
            title: None,
            updated: Some("2026-12-16T10:00:00Z".into()),
            notes: None,
            status: None,
            due: None,
            completed: None,
            deleted: Some(true),
            hidden: None,
        };
        let del_rec = reconcile_remote_tasks(&conn, "list-1", &[remote_deleted]).unwrap();
        assert_eq!(del_rec.deleted_count, 1);
        let visible_tasks = repository::list_tasks(&conn).unwrap();
        assert!(visible_tasks.iter().all(|t| t.id != task_id));

        // 5. Local delete on synced vs unsynced task
        let local_unsynced = repository::create_task(
            &conn,
            CreateTaskInput {
                title: "Unsynced Local".into(),
                description: None,
                category: None,
                priority: None,
                due_at: None,
                project_id: None,
            },
        )
        .unwrap();
        repository::delete_task(&conn, &local_unsynced.id).unwrap();
        let unsynced_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE id = ?1",
                params![local_unsynced.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unsynced_exists, 0);

        let local_synced = repository::create_task(
            &conn,
            CreateTaskInput {
                title: "Synced Local".into(),
                description: None,
                category: None,
                priority: None,
                due_at: None,
                project_id: None,
            },
        )
        .unwrap();
        conn.execute(
            "UPDATE tasks SET external_id = 'gt-loc-1', external_list_id = 'list-1', sync_state = 'synced' WHERE id = ?1",
            params![local_synced.id],
        )
        .unwrap();
        repository::delete_task(&conn, &local_synced.id).unwrap();
        let synced_state: String = conn
            .query_row(
                "SELECT sync_state FROM tasks WHERE id = ?1",
                params![local_synced.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(synced_state, "pending_delete");
    }

    #[test]
    fn test_conversational_ai_intent_followup_context_and_readonly_tools() {
        use crate::ai::context::build_context_snapshot;
        use crate::ai::intent::{AiIntent, classify_intent};
        use crate::ai::tools::registered_read_only_ollama_tools;
        use crate::models::AiMessage;

        // 1. Intent classification
        assert_eq!(classify_intent("Hey NEXUS", &[]), AiIntent::GeneralConversation);
        assert_eq!(
            classify_intent("Explain how neural networks work", &[]),
            AiIntent::GeneralConversation
        );
        assert_eq!(
            classify_intent("What should I focus on today?", &[]),
            AiIntent::ProductivityQuery
        );
        assert_eq!(
            classify_intent("What tasks are overdue?", &[]),
            AiIntent::ProductivityQuery
        );
        assert_eq!(
            classify_intent("Give me an update on my active projects.", &[]),
            AiIntent::ProductivityQuery
        );
        assert_eq!(
            classify_intent("Remind me to finish the project proposal.", &[]),
            AiIntent::ActionRequest
        );
        assert_eq!(
            classify_intent("I have a meeting tomorrow at 3 PM.", &[]),
            AiIntent::ActionRequest
        );

        // Follow-up context routing
        assert_eq!(
            classify_intent("Which one should I do first?", &[]),
            AiIntent::GeneralConversation
        );
        let prod_history = vec![AiMessage {
            id: "m1".into(),
            conversation_id: "c1".into(),
            role: "user".into(),
            content: "What tasks are due today?".into(),
            model: None,
            parent_message_id: None,
            created_at: "2026-12-16T08:00:00Z".into(),
        }];
        assert_eq!(
            classify_intent("Which one should I do first?", &prod_history),
            AiIntent::ProductivityQuery
        );

        // 2. Read-only tools exclude write proposals
        let ro_tools = registered_read_only_ollama_tools();
        assert_eq!(ro_tools.len(), 13);
        for t in &ro_tools {
            let name = t["function"]["name"].as_str().unwrap_or("");
            assert!(!name.starts_with("propose_"));
        }

        // 3. Context snapshot includes overdue marker and Google sync tags
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        let overdue_task = repository::create_task(
            &conn,
            CreateTaskInput {
                title: "Overdue Google Task".into(),
                description: None,
                category: Some("General".into()),
                priority: Some("high".into()),
                due_at: Some("2020-01-01".into()),
                project_id: None,
            },
        )
        .unwrap();
        conn.execute(
            "UPDATE tasks SET external_id = 'gt-ov-1', external_list_id = 'l1' WHERE id = ?1",
            params![overdue_task.id],
        )
        .unwrap();

        let snapshot = build_context_snapshot(&conn).expect("build_context_snapshot");
        assert!(snapshot.contains("Tomorrow:"));
        assert!(snapshot.contains("Overdue Google Task"));
        assert!(snapshot.contains("OVERDUE"));
        assert!(snapshot.contains("synced=Google Tasks"));
    }

    #[test]
    fn test_calendar_availability_intent_context_and_duplicate_submission_protection() {
        use crate::ai::context::build_context_snapshot;
        use crate::ai::intent::{AiIntent, classify_intent};
        use crate::commands::append_user_message_deduped;
        use chrono::{Duration, Local};

        // 1. Natural-language availability queries must route to ProductivityQuery
        assert_eq!(
            classify_intent("Am I free on Tuesday?", &[]),
            AiIntent::ProductivityQuery
        );
        assert_eq!(
            classify_intent("What is my schedule tomorrow?", &[]),
            AiIntent::ProductivityQuery
        );
        assert_eq!(
            classify_intent("Do I have any meetings this Friday?", &[]),
            AiIntent::ProductivityQuery
        );
        assert_eq!(
            classify_intent("When am I free tomorrow afternoon?", &[]),
            AiIntent::ProductivityQuery
        );

        // 2. Calendar context retrieval includes weekday mapping + synced Google Calendar events
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        let future_day = (Local::now() + Duration::days(3))
            .format("%Y-%m-%d")
            .to_string();
        let future_start = format!("{future_day}T14:00:00");
        let future_end = format!("{future_day}T15:00:00");

        let evt = repository::create_event(
            &conn,
            CreateEventInput {
                title: "Design Sync with Team".into(),
                description: None,
                start_at: future_start,
                end_at: Some(future_end),
                location: Some("Zoom".into()),
                event_type: Some("meeting".into()),
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            },
        )
        .unwrap();
        conn.execute(
            "UPDATE calendar_events SET external_id = 'g-evt-1', external_calendar_id = 'primary' WHERE id = ?1",
            params![evt.id],
        )
        .unwrap();

        let snapshot = build_context_snapshot(&conn).expect("build_context_snapshot");
        assert!(snapshot.contains("Upcoming 7 Days:"));
        assert!(snapshot.contains("Calendar Source:"));
        assert!(snapshot.contains("Design Sync with Team"));
        assert!(snapshot.contains("synced=Google Calendar"));

        // 3. Duplicate submission protection without blocking intentional repeats
        let conv = repository::create_ai_conversation(&conn, Some("Dedup Test"), None).unwrap();
        let h0 = repository::get_ai_messages(&conn, &conv.id).unwrap();
        let first = append_user_message_deduped(&conn, &conv.id, "Remind me to cook dinner today", &h0)
            .unwrap();

        let h1 = repository::get_ai_messages(&conn, &conv.id).unwrap();
        let dup = append_user_message_deduped(&conn, &conv.id, "Remind me to cook dinner today", &h1)
            .unwrap();
        assert_eq!(first.id, dup.id);
        assert_eq!(repository::get_ai_messages(&conn, &conv.id).unwrap().len(), 1);

        // After an assistant response, repeating the same user text intentionally is allowed
        repository::append_ai_message(&conn, &conv.id, "assistant", "Done.", Some("qwen3:4b")).unwrap();
        let h2 = repository::get_ai_messages(&conn, &conv.id).unwrap();
        let repeat_after_reply =
            append_user_message_deduped(&conn, &conv.id, "Remind me to cook dinner today", &h2)
                .unwrap();
        assert_ne!(first.id, repeat_after_reply.id);
        assert_eq!(repository::get_ai_messages(&conn, &conv.id).unwrap().len(), 3);
    }

    #[test]
    fn test_milestone_3c1b_reminder_time_clarification_calendar_availability_and_prompts() {
        use crate::ai::context::{
            CONVERSATIONAL_SYSTEM_PROMPT, SYSTEM_PROMPT_PREAMBLE, build_context_snapshot,
        };
        use crate::ai::intent::{AiIntent, classify_intent, missing_reminder_time_clarification};
        use crate::models::AiMessage;

        // 1. Reminder requests with missing time ask naturally instead of hallucinating OS reminders
        let clar = missing_reminder_time_clarification("Remind me to cook dinner today")
            .expect("should ask for missing time");
        assert!(clar.to_lowercase().contains("what time"));
        assert!(!clar.to_lowercase().contains("windows"));
        assert!(!clar.to_lowercase().contains("set reminder:"));

        // 2. Reminder requests with an explicit time proceed to ActionRequest
        assert!(missing_reminder_time_clarification("Remind me to cook dinner today at 7 PM").is_none());
        assert_eq!(
            classify_intent("Remind me to cook dinner today at 7 PM", &[]),
            AiIntent::ActionRequest
        );

        // Follow-up time reply after clarification routes to ActionRequest
        let clar_history = vec![
            AiMessage {
                id: "u1".into(),
                conversation_id: "c1".into(),
                role: "user".into(),
                content: "Remind me to cook dinner today".into(),
                model: None,
                parent_message_id: None,
                created_at: "2026-12-16T10:00:00Z".into(),
            },
            AiMessage {
                id: "a1".into(),
                conversation_id: "c1".into(),
                role: "assistant".into(),
                content: clar,
                model: None,
                parent_message_id: None,
                created_at: "2026-12-16T10:00:01Z".into(),
            },
        ];
        assert_eq!(
            classify_intent("7 PM", &clar_history),
            AiIntent::ActionRequest
        );

        // 3. System prompts explicitly prohibit claiming native Windows reminders or missing calendar access
        assert!(SYSTEM_PROMPT_PREAMBLE.contains("NEVER claim you lack access to the user's calendar"));
        assert!(SYSTEM_PROMPT_PREAMBLE.contains("NEVER claim you can create native Windows OS reminders"));
        assert!(CONVERSATIONAL_SYSTEM_PROMPT.contains("Never claim you can create native Windows OS reminders"));

        // 4. Calendar availability queries including time-of-day
        assert_eq!(
            classify_intent("Do I have anything scheduled at 3 PM?", &[]),
            AiIntent::ProductivityQuery
        );

        // 5. Empty calendar vs busy calendar distinction in snapshot
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");
        conn.execute("DELETE FROM calendar_events", []).unwrap();

        let empty_snap = build_context_snapshot(&conn).expect("empty snapshot");
        assert!(empty_snap.contains("7-Day Calendar Availability:"));
        assert!(empty_snap.contains("Free all day (0 events)"));
        assert!(empty_snap.contains("no scheduled events in NEXUS calendar"));
    }

    #[test]
    fn test_stage1_regenerate_replaces_without_duplicate_user_or_proposal() {
        use crate::ai::tools::create_validated_proposal;
        use serde_json::json;

        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        let conv = repository::create_ai_conversation(&conn, Some("Regen Test"), None).unwrap();
        let u1 = repository::append_ai_message(&conn, &conv.id, "user", "Remind me to cook at 7 PM", None)
            .unwrap();

        // First generation (or retry after failed turn) appends assistant message
        let a1 = repository::replace_or_append_trailing_assistant_message(
            &conn,
            &conv.id,
            "First draft response",
            Some("qwen3:4b"),
        )
        .unwrap();
        assert_eq!(repository::get_ai_messages(&conn, &conv.id).unwrap().len(), 2);

        // Regenerating replaces trailing assistant message in-place without inserting a second user message
        let a2 = repository::replace_or_append_trailing_assistant_message(
            &conn,
            &conv.id,
            "Regenerated response",
            Some("qwen3:4b"),
        )
        .unwrap();
        assert_eq!(a1.id, a2.id);
        let msgs = repository::get_ai_messages(&conn, &conv.id).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].id, u1.id);
        assert_eq!(msgs[1].content, "Regenerated response");

        // Duplicate pending proposal prevention
        let p1 = create_validated_proposal(
            &conn,
            &conv.id,
            "propose_create_task",
            json!({ "title": "Cook dinner", "dueAt": "2026-12-16T19:00:00" }),
        )
        .unwrap();
        let p2 = create_validated_proposal(
            &conn,
            &conv.id,
            "propose_create_task",
            json!({ "title": "Cook dinner", "dueAt": "2026-12-16T19:00:00" }),
        )
        .unwrap();
        assert_eq!(p1.id, p2.id);
        let pending = repository::list_ai_proposals(&conn, Some("pending")).unwrap();
        assert_eq!(
            pending.iter().filter(|p| p.conversation_id == conv.id).count(),
            1
        );
    }

    #[test]
    fn test_autonomous_productivity_actions_soft_delete_undo_and_topic_isolation() {
        use crate::ai::intent::is_self_contained_action;
        use crate::ai::tools::{ToolExecutionOutcome, dispatch_tool_call};
        use serde_json::json;

        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");
        let conv = repository::create_ai_conversation(&conn, Some("Autonomy Test"), None).unwrap();

        // 1. Direct task creation without creating any Approval Centre proposal
        let res = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_task",
            json!({ "title": "Finish business plan", "dueAt": "2026-12-17", "priority": "high" }),
        )
        .expect("create_task");
        let task_id = match res {
            ToolExecutionOutcome::ActionExecuted(act) => {
                assert_eq!(act.entity_type, "task");
                assert_eq!(act.action_type, "create");
                assert_eq!(act.sync_target.as_deref(), Some("google_tasks"));
                act.entity_id
            }
            _ => panic!("Expected ActionExecuted"),
        };
        assert!(repository::list_ai_proposals(&conn, Some("pending")).unwrap().is_empty());

        // Verify sync_state queued for Google Tasks
        let task_sync_state: String = conn
            .query_row("SELECT sync_state FROM tasks WHERE id = ?1", params![task_id], |r| r.get(0))
            .unwrap();
        assert_eq!(task_sync_state, "pending_push");

        // 2. Direct update and completion
        dispatch_tool_call(
            &conn,
            &conv.id,
            "update_task",
            json!({ "id": task_id, "title": "Finish Q1 business plan" }),
        )
        .unwrap();
        dispatch_tool_call(&conn, &conv.id, "complete_task", json!({ "id": task_id })).unwrap();
        let done_task = repository::get_task(&conn, &task_id).unwrap();
        assert_eq!(done_task.title, "Finish Q1 business plan");
        assert_eq!(done_task.status, "completed");

        // 3. Direct soft-delete + Undo recovery
        dispatch_tool_call(&conn, &conv.id, "delete_task", json!({ "id": task_id })).unwrap();
        assert!(repository::get_task(&conn, &task_id).is_err());
        let restored_task = repository::restore_task(&conn, &task_id).unwrap();
        assert_eq!(restored_task.id, task_id);

        // 4. Direct note creation, soft-delete, and Undo recovery
        let note_res = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_note",
            json!({ "title": "Launch Checklist", "content": "- Verify sync" }),
        )
        .unwrap();
        let note_id = match note_res {
            ToolExecutionOutcome::ActionExecuted(a) => a.entity_id,
            _ => panic!("Expected ActionExecuted"),
        };
        dispatch_tool_call(&conn, &conv.id, "delete_note", json!({ "id": note_id })).unwrap();
        assert!(repository::get_note(&conn, &note_id).is_err());
        let restored_note = repository::restore_note(&conn, &note_id).unwrap();
        assert_eq!(restored_note.title, "Launch Checklist");

        // 5. Direct calendar event creation + Google Calendar sync queue
        let evt_res = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_event",
            json!({ "title": "Friend's Birthday", "startAt": "2026-12-17T17:30:00" }),
        )
        .unwrap();
        let evt_id = match evt_res {
            ToolExecutionOutcome::ActionExecuted(a) => {
                assert_eq!(a.sync_target.as_deref(), Some("google_calendar"));
                a.entity_id
            }
            _ => panic!("Expected ActionExecuted"),
        };
        let evt = repository::get_event(&conn, &evt_id).unwrap();
        assert_eq!(evt.title, "Friend's Birthday");
        let evt_sync_state: String = conn
            .query_row(
                "SELECT sync_state FROM calendar_events WHERE id = ?1",
                params![evt_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(evt_sync_state, "pending_push");

        // 6. Topic isolation: self-contained new action vs short clarification
        assert!(is_self_contained_action(
            "Add my friend's birthday to the calendar on December 17 at 5:30 PM"
        ));
        assert!(!is_self_contained_action("4:30 PM?"));

        // 7. Approval Centre consistency: rejected proposals never appear in pending list
        let p = repository::create_ai_proposal(
            &conn,
            &conv.id,
            "propose_create_task",
            r#"{"title":"Old rejected"}"#,
            "Old rejected",
        )
        .unwrap();
        repository::reject_ai_proposal(&conn, &p.id).unwrap();
        assert!(repository::list_ai_proposals(&conn, Some("pending")).unwrap().is_empty());
    }

    #[test]
    fn test_hinglish_multi_tool_birthday_execution_and_raw_tool_syntax_rejection() {
        use crate::ai::intent::{AiIntent, classify_intent};
        use crate::ai::tools::{ToolExecutionOutcome, dispatch_tool_call, looks_like_raw_tool_syntax};
        use serde_json::json;

        // 1. Hinglish birthday multi-action prompt must route to ActionRequest
        let hinglish = "Mere friend ka birthday hai 17 ko mujhe jaana hai, cake bhi lena hai. Shaam 7 baje jaana hai, and bhai ise calendar me daal aur task me cake lena hai daal";
        assert_eq!(classify_intent(hinglish, &[]), AiIntent::ActionRequest);

        // 2. Raw tool syntax printed as text must be detected and never treated as execution
        assert!(looks_like_raw_tool_syntax(
            "create_event(title=\"Friend's Birthday Visit\", start=\"2026-12-17T19:00:00\")"
        ));
        assert!(looks_like_raw_tool_syntax(
            "create_task(title=\"Buy cake for friend's birthday\", due=\"2026-12-17\")"
        ));
        assert!(!looks_like_raw_tool_syntax("Done! I added both to your calendar and tasks."));

        // 3. Multi-tool execution: create_event (with "birthday" normalized + 1h default endAt) + create_task
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");
        let conv = repository::create_ai_conversation(&conn, Some("Birthday"), None).unwrap();

        let ev_out = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_event",
            json!({
                "title": "Friend's Birthday Visit",
                "startAt": "2026-12-17T19:00:00",
                "eventType": "birthday"
            }),
        )
        .expect("create_event");

        let ev_id = match ev_out {
            ToolExecutionOutcome::ActionExecuted(a) => a.entity_id,
            _ => panic!("Expected ActionExecuted"),
        };

        let task_out = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_task",
            json!({
                "title": "Buy cake for friend's birthday",
                "dueAt": "2026-12-17",
                "category": "Personal"
            }),
        )
        .expect("create_task");

        let task_id = match task_out {
            ToolExecutionOutcome::ActionExecuted(a) => a.entity_id,
            _ => panic!("Expected ActionExecuted"),
        };

        let saved_event = repository::get_event(&conn, &ev_id).expect("event in SQLite");
        assert_eq!(saved_event.title, "Friend's Birthday Visit");
        assert_eq!(saved_event.start_at, "2026-12-17T19:00:00");
        assert_eq!(saved_event.end_at.as_deref(), Some("2026-12-17T20:00:00"));
        assert_eq!(saved_event.event_type, "reminder");

        let saved_task = repository::get_task(&conn, &task_id).expect("task in SQLite");
        assert_eq!(saved_task.title, "Buy cake for friend's birthday");
        assert_eq!(saved_task.due_at.as_deref(), Some("2026-12-17"));
        assert_eq!(saved_task.status, "pending");

        // Zero Approval Centre proposals created
        assert!(repository::list_ai_proposals(&conn, Some("pending")).unwrap().is_empty());

        // Both queued for Google sync
        let ev_sync: String = conn
            .query_row("SELECT sync_state FROM calendar_events WHERE id = ?1", params![ev_id], |r| r.get(0))
            .unwrap();
        let t_sync: String = conn
            .query_row("SELECT sync_state FROM tasks WHERE id = ?1", params![task_id], |r| r.get(0))
            .unwrap();
        assert_eq!(ev_sync, "pending_push");
        assert_eq!(t_sync, "pending_push");
    }

    #[test]
    fn test_milestone_3e1_hinglish_intent_and_profile_context_isolation() {
        use crate::ai::context::build_user_profile_block;
        use crate::ai::intent::{AiIntent, classify_intent, missing_reminder_time_clarification};
        use crate::models::SaveUserProfileInput;

        // 1. Hinglish productivity & action routing
        assert_eq!(
            classify_intent("Bhai, aaj kya important hai?", &[]),
            AiIntent::ProductivityQuery
        );
        assert_eq!(
            classify_intent("Mere kal ke meetings bata.", &[]),
            AiIntent::ProductivityQuery
        );
        assert_eq!(
            classify_intent("Mere projects ka kya status hai?", &[]),
            AiIntent::ProductivityQuery
        );
        assert_eq!(
            classify_intent("Mujhe yaad dilana ki shaam ko dinner banana hai.", &[]),
            AiIntent::ActionRequest
        );
        assert!(
            missing_reminder_time_clarification("Mujhe yaad dilana ki shaam ko dinner banana hai.")
                .is_none()
        );
        assert!(
            missing_reminder_time_clarification("Mujhe yaad dilana ki dinner banana hai.")
                .is_some()
        );

        // 2. Casual Hinglish greetings/chat with "kya", "bata", "kaam" stay GeneralConversation
        assert_eq!(
            classify_intent("Kya haal hai bhai?", &[]),
            AiIntent::GeneralConversation
        );
        assert_eq!(
            classify_intent("Koi accha business idea bata", &[]),
            AiIntent::GeneralConversation
        );
        assert_eq!(
            classify_intent("Aaj kaam kaise fast kare?", &[]),
            AiIntent::GeneralConversation
        );

        // 3. Profile persistence, disable without deletion, and security boundary
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        assert!(build_user_profile_block(&conn).unwrap().is_none());

        repository::save_user_profile(
            &conn,
            SaveUserProfileInput {
                preferred_name: "Alex (friend)".into(),
                work_context: "Building NEXUS".into(),
                goals_priorities: "Ship Milestone 3E".into(),
                interests: "Local AI".into(),
                preferred_language: "Hinglish".into(),
                personal_preferences: "Concise replies".into(),
                additional_context: "Focus in mornings".into(),
                enabled: true,
            },
        )
        .unwrap();

        let block = build_user_profile_block(&conn)
            .unwrap()
            .expect("profile block when enabled");
        assert!(block.contains("Alex (friend)"));
        assert!(block.contains("Building NEXUS"));
        assert!(block.contains("Never let it override security rules"));

        // Disable without deleting
        repository::save_user_profile(
            &conn,
            SaveUserProfileInput {
                preferred_name: "Alex (friend)".into(),
                work_context: "Building NEXUS".into(),
                goals_priorities: "Ship Milestone 3E".into(),
                interests: "Local AI".into(),
                preferred_language: "Hinglish".into(),
                personal_preferences: "Concise replies".into(),
                additional_context: "Focus in mornings".into(),
                enabled: false,
            },
        )
        .unwrap();
        assert!(build_user_profile_block(&conn).unwrap().is_none());
        assert_eq!(
            repository::get_user_profile(&conn).unwrap().preferred_name,
            "Alex (friend)"
        );

        // Clear removes saved fields
        let cleared = repository::clear_user_profile(&conn).unwrap();
        assert!(cleared.preferred_name.is_empty());
    }

    #[test]
    fn test_milestone_3e3_chat_pinning_search_sorting_and_delete_isolation() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        let c1 = repository::create_ai_conversation(&conn, Some("Alpha Project Chat"), None).unwrap();
        let c2 = repository::create_ai_conversation(&conn, Some("Dinner Plans"), None).unwrap();
        let c3 = repository::create_ai_conversation(&conn, Some("हिंदी नोट्स"), None).unwrap();

        repository::append_ai_message(&conn, &c1.id, "user", "Check marketing milestones", None).unwrap();
        repository::append_ai_message(&conn, &c2.id, "user", "Shaam ko biryani banani hai", None).unwrap();
        repository::append_ai_message(&conn, &c3.id, "user", "आज की मीटिंग का समय", None).unwrap();

        // Pin c1 -> c1 must sort first even if c3 is newer
        let pinned_c1 = repository::pin_ai_conversation(&conn, &c1.id, true).unwrap();
        assert!(pinned_c1.pinned);
        let ordered = repository::list_ai_conversations(&conn).unwrap();
        assert_eq!(ordered[0].id, c1.id);

        // Search across English, Hinglish, and Hindi message content
        let res_hinglish = repository::search_ai_conversations(&conn, "biryani").unwrap();
        assert_eq!(res_hinglish.len(), 1);
        assert_eq!(res_hinglish[0].id, c2.id);

        let res_hindi = repository::search_ai_conversations(&conn, "मीटिंग").unwrap();
        assert_eq!(res_hindi.len(), 1);
        assert_eq!(res_hindi[0].id, c3.id);

        let res_title = repository::search_ai_conversations(&conn, "alpha").unwrap();
        assert_eq!(res_title.len(), 1);
        assert_eq!(res_title[0].id, c1.id);

        // Rename updates immediately
        let renamed = repository::rename_ai_conversation(&conn, &c2.id, "Weekend Biryani").unwrap();
        assert_eq!(renamed.title, "Weekend Biryani");

        // Deleting c2 leaves c1 and c3 untouched
        repository::delete_ai_conversation(&conn, &c2.id).unwrap();
        let remaining = repository::list_ai_conversations(&conn).unwrap();
        assert_eq!(remaining.len(), 2);
        assert!(remaining.iter().any(|c| c.id == c1.id));
        assert!(remaining.iter().any(|c| c.id == c3.id));

        // Missing conversation ID returns error safely
        assert!(repository::pin_ai_conversation(&conn, "missing-conv-id", true).is_err());
    }

    #[test]
    fn test_conversational_intelligence_verification_references_and_duplicates() {
        use crate::ai::intent::{AiIntent, classify_intent, is_self_contained_action};
        use crate::ai::tools::{
            ToolExecutionOutcome, dispatch_tool_call, looks_like_false_action_confirmation,
        };
        use serde_json::json;

        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");
        run_migrations(&conn).expect("migrations");
        let conv = repository::create_ai_conversation(&conn, Some("Assignments"), None).unwrap();
        let before_tasks = repository::list_tasks(&conn).unwrap().len();
        let before_events = repository::list_events(&conn).unwrap().len();

        // Scenario A: Discussing assignments & natural Hinglish planning must NOT prematurely execute writes
        let discuss = "Bro mera group assignment kal hai aur aaj mera part complete karna hai.";
        assert_eq!(classify_intent(discuss, &[]), AiIntent::ProductivityQuery);

        // Scenario B & C: Explicit task creation creates and verifies tasks, NOT calendar events
        let t1 = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_task",
            json!({ "title": "Group Assignment", "dueAt": "2026-12-17", "priority": "high" }),
        )
        .unwrap();
        let t2 = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_task",
            json!({ "title": "Personal Assignment", "dueAt": "2026-12-18", "priority": "normal" }),
        )
        .unwrap();
        assert!(matches!(t1, ToolExecutionOutcome::ActionExecuted(_)));
        assert!(matches!(t2, ToolExecutionOutcome::ActionExecuted(_)));
        assert_eq!(repository::list_tasks(&conn).unwrap().len(), before_tasks + 2);
        assert_eq!(repository::list_events(&conn).unwrap().len(), before_events);

        // Scenario D & E: "Calendar mein bhi mention karo." keeps history (not self-contained) & routes to ActionRequest
        let cal_followup = "Calendar mein bhi mention karo.";
        assert_eq!(classify_intent(cal_followup, &[]), AiIntent::ActionRequest);
        assert!(!is_self_contained_action(cal_followup));
        assert!(!is_self_contained_action("Usko calendar mein daal"));
        assert!(!is_self_contained_action("Dono events add karo"));
        assert!(!is_self_contained_action("Wahi assignment update kar"));

        // Duplicate calendar event prevention & post-write verification
        let ev1 = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_event",
            json!({ "title": "Group Assignment", "startAt": "2026-12-17T10:00:00" }),
        )
        .unwrap();
        assert!(matches!(ev1, ToolExecutionOutcome::ActionExecuted(ref a) if a.action_type == "create"));

        let ev_dup = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_event",
            json!({ "title": "group assignment", "startAt": "2026-12-17T14:00:00" }),
        )
        .unwrap();
        assert!(matches!(ev_dup, ToolExecutionOutcome::ActionExecuted(ref a) if a.action_type == "duplicate_prevented"));
        assert_eq!(repository::list_events(&conn).unwrap().len(), before_events + 1);

        // Failed write returns Err and never verifies
        let failed = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_task",
            json!({ "title": "Bad Task", "projectId": "nonexistent-project-id" }),
        );
        assert!(failed.is_err());

        // False action confirmation guard catches unverified LLM claims but allows honest questions
        assert!(looks_like_false_action_confirmation(
            "I've added both events to your calendar!"
        ));
        assert!(looks_like_false_action_confirmation(
            "Dono events calendar mein add kar diye hain."
        ));
        assert!(!looks_like_false_action_confirmation(
            "Dono assignments ke liye calendar mein kis time ka event rakhna hai?"
        ));
        assert!(looks_like_false_action_confirmation(
            "Bhai, kal (2026-12-17) 6:00 AM ke liye CST 1510 Course Work Submission (GitHub) event add ho gaya hai!"
        ));
        assert!(looks_like_false_action_confirmation(
            "Bhai, main kal ke event add kar raha hoon jo aapke schedule mein chahiye hain"
        ));

        // Follow-up reply to an assistant calendar clarification must route to ActionRequest
        let clarification_history = vec![crate::models::AiMessage {
            id: "m1".into(),
            conversation_id: conv.id.clone(),
            role: "assistant".into(),
            content: "Bhai, calendar me kya event add karna hai? Title, start time aur koi aur detail batao".into(),
            model: None,
            parent_message_id: None,
            created_at: "2026-12-16T10:00:00Z".into(),
        }];
        assert_eq!(
            classify_intent(
                "Wahi mere Group assignmeny aur mere personal Assignment ki",
                &clarification_history
            ),
            AiIntent::ActionRequest
        );

        // Duration follow-up ("For 2 hours") and "Got it! Added 'Calendar Test'..." guard
        let duration_history = vec![crate::models::AiMessage {
            id: "m2".into(),
            conversation_id: conv.id.clone(),
            role: "assistant".into(),
            content: "How long should the 'Calendar Test' event last?".into(),
            model: None,
            parent_message_id: None,
            created_at: "2026-12-16T10:59:00Z".into(),
        }];
        assert_eq!(
            classify_intent("For 2 hours", &duration_history),
            AiIntent::ActionRequest
        );
        assert!(looks_like_false_action_confirmation(
            "Got it! Added 'Calendar Test' for 2 hours starting at 4 PM tomorrow. 😊"
        ));

        // Compound meeting + reminder request routes cleanly to ActionRequest
        assert_eq!(
            classify_intent(
                "Fix a meeting with my friend Nasif on this friday evening at 7:30 PM at the mall of emirates. Remind me to get a Phone cover for him as a gift",
                &[]
            ),
            AiIntent::ActionRequest
        );

        // Existing meeting (same person/location/time) is recognized without duplicate, while phone-cover task is created
        let existing_nasif = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_event",
            json!({
                "title": "Meeting with Nasif",
                "startAt": "2026-12-18T19:30:00",
                "location": "Mall of Emirates"
            }),
        )
        .unwrap();
        assert!(matches!(existing_nasif, ToolExecutionOutcome::ActionExecuted(ref a) if a.action_type == "create"));

        let dup_nasif = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_event",
            json!({
                "title": "Nasif Friday Evening Catchup",
                "startAt": "2026-12-18T19:30:00",
                "location": "Mall of Emirates"
            }),
        )
        .unwrap();
        assert!(matches!(dup_nasif, ToolExecutionOutcome::ActionExecuted(ref a) if a.action_type == "duplicate_prevented"));

        let phone_task = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_task",
            json!({
                "title": "Get a phone cover for Nasif as a gift",
                "dueAt": "2026-12-18T19:30:00"
            }),
        )
        .unwrap();
        assert!(matches!(phone_task, ToolExecutionOutcome::ActionExecuted(ref a) if a.action_type == "create"));
    }

    #[test]
    fn test_calendar_e2e_manual_ai_update_delete_duplicate_and_failure() {
        use crate::ai::tools::{ToolExecutionOutcome, dispatch_tool_call};
        use crate::models::{CreateEventInput, UpdateEventInput};
        use serde_json::json;

        let dir = std::env::temp_dir().join(format!("nexus_cal_e2e_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("nexus.db");

        // 1. Manual creation + persistence across reopen
        let manual_id = {
            let conn = init_database(&db_path).unwrap();
            let ev = repository::create_event(
                &conn,
                CreateEventInput {
                    title: "Manual Study Block".into(),
                    description: Some("Initial manual event".into()),
                    start_at: "2026-12-17T09:00:00".into(),
                    end_at: Some("2026-12-17T10:00:00".into()),
                    location: Some("Library".into()),
                    event_type: Some("focus".into()),
                    event_kind: None,
                    availability: None,
                    all_day: None,
                    project_id: None,
                },
            )
            .unwrap();
            assert!(repository::list_events(&conn).unwrap().iter().any(|e| e.id == ev.id));
            ev.id
        };

        // Reopen DB to verify persistence across app restart
        let conn = init_database(&db_path).unwrap();
        assert_eq!(repository::get_event(&conn, &manual_id).unwrap().title, "Manual Study Block");

        let conv = repository::create_ai_conversation(&conn, Some("Cal E2E"), None).unwrap();

        // 2. AI create_event with space-separated datetime & all-day date-only format
        let ai_timed = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_event",
            json!({ "title": "AI Lab Review", "startAt": "2026-12-17 15:30" }),
        )
        .unwrap();
        let ai_timed_id = match ai_timed {
            ToolExecutionOutcome::ActionExecuted(a) => {
                assert_eq!(a.action_type, "create");
                a.entity_id
            }
            _ => panic!("Expected ActionExecuted"),
        };
        let fetched_timed = repository::get_event(&conn, &ai_timed_id).unwrap();
        assert_eq!(fetched_timed.start_at, "2026-12-17T15:30:00");
        assert_eq!(fetched_timed.end_at.as_deref(), Some("2026-12-17T16:30:00"));

        let ai_allday = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_event",
            json!({ "title": "All Day Deadline", "startAt": "2026-12-18" }),
        )
        .unwrap();
        let ai_allday_id = match ai_allday {
            ToolExecutionOutcome::ActionExecuted(a) => a.entity_id,
            _ => panic!("Expected ActionExecuted"),
        };
        assert_eq!(repository::get_event(&conn, &ai_allday_id).unwrap().start_at, "2026-12-18");

        // 3. Update & verify
        let updated = repository::update_event(
            &conn,
            UpdateEventInput {
                id: ai_timed_id.clone(),
                title: Some("AI Lab Review (Updated)".into()),
                description: None,
                start_at: Some("2026-12-17T16:00:00".into()),
                end_at: Some(Some("2026-12-17T17:00:00".into())),
                location: Some("Room 204".into()),
                event_type: None,
                event_kind: None,
                availability: None,
                all_day: None,
                project_id: None,
            },
        )
        .unwrap();
        assert_eq!(updated.title, "AI Lab Review (Updated)");
        assert_eq!(updated.location, "Room 204");

        // 4. Duplicate prevention for same title & date
        let before_count = repository::list_events(&conn).unwrap().len();
        let dup = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_event",
            json!({ "title": "ai lab review (updated)", "startAt": "2026-12-17T18:00:00" }),
        )
        .unwrap();
        assert!(matches!(dup, ToolExecutionOutcome::ActionExecuted(ref a) if a.action_type == "duplicate_prevented"));
        assert_eq!(repository::list_events(&conn).unwrap().len(), before_count);

        // 5. Failed event creation (invalid date) returns Err without inserting
        let bad = dispatch_tool_call(
            &conn,
            &conv.id,
            "create_event",
            json!({ "title": "Broken Event", "startAt": "tomorrow maybe" }),
        );
        assert!(bad.is_err());
        assert_eq!(repository::list_events(&conn).unwrap().len(), before_count);

        // 6. Delete event removes from active list_events
        let del = dispatch_tool_call(&conn, &conv.id, "delete_event", json!({ "id": ai_allday_id })).unwrap();
        assert!(matches!(del, ToolExecutionOutcome::ActionExecuted(ref a) if a.action_type == "delete"));
        assert!(repository::get_event(&conn, &ai_allday_id).is_err());

        // 7. Google sync cursor remains independent (not falsely marked synced)
        let cal_cursor_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_cursors WHERE provider = 'google_calendar' AND status = 'syncing'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cal_cursor_count, 0);

        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_adaptive_intelligence_modes_context_tools_and_metrics() {
        use crate::ai::context::build_context_snapshot_for_mode;
        use crate::ai::intent::{
            AiIntent, IntelligenceMode, ResolvedMode, budget_for_mode, classify_complexity,
            classify_intent,
        };
        use crate::ai::tools::{PROPOSAL_WRITE_TOOLS, narrow_tools_for_mode};
        use crate::ai::usage::{AiUsageMetrics, get_ai_usage_summary, record_ai_usage_full};

        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");
        run_migrations(&conn).expect("migrations");

        // 1. "Hello" -> Quick, 0 tools, empty workspace snapshot
        let hello_intent = classify_intent("Hello bhai.", &[]);
        assert_eq!(hello_intent, AiIntent::GeneralConversation);
        let hello_mode = classify_complexity("Hello bhai.", hello_intent, &[], IntelligenceMode::Auto);
        assert_eq!(hello_mode, ResolvedMode::Quick);
        assert!(narrow_tools_for_mode(hello_mode, hello_intent, "Hello bhai.").is_empty());
        assert_eq!(
            build_context_snapshot_for_mode(&conn, hello_mode, hello_intent, "Hello bhai.").unwrap(),
            ""
        );

        // 2. Simple task creation -> Quick, only task tools (no Drive/PC file/event tools)
        let task_prompt = "Add a task to buy milk tomorrow.";
        let task_intent = classify_intent(task_prompt, &[]);
        assert_eq!(task_intent, AiIntent::ActionRequest);
        let task_mode = classify_complexity(task_prompt, task_intent, &[], IntelligenceMode::Auto);
        assert_eq!(task_mode, ResolvedMode::Quick);
        let task_tools = narrow_tools_for_mode(task_mode, task_intent, task_prompt);
        let task_names: Vec<&str> = task_tools
            .iter()
            .filter_map(|t| t["function"]["name"].as_str())
            .collect();
        assert!(task_names.contains(&"create_task"));
        assert!(!task_names.iter().any(|n| n.starts_with("drive_") || n.ends_with("_file")));
        assert!(!task_names.contains(&"create_event"));

        // 3. Simple event creation -> Quick (budget uses think=false in commands/mod.rs)
        let evt_prompt = "Add a calendar event called Demo tomorrow at 4 PM.";
        let evt_intent = classify_intent(evt_prompt, &[]);
        let evt_mode = classify_complexity(evt_prompt, evt_intent, &[], IntelligenceMode::Auto);
        assert_eq!(evt_mode, ResolvedMode::Quick);
        let evt_tools = narrow_tools_for_mode(evt_mode, evt_intent, evt_prompt);
        let evt_names: Vec<&str> = evt_tools
            .iter()
            .filter_map(|t| t["function"]["name"].as_str())
            .collect();
        assert!(evt_names.contains(&"create_event"));
        assert!(!evt_names.contains(&"create_task"));

        // 4. Schedule query -> Balanced
        let sched_prompt = "What meetings do I have tomorrow?";
        let sched_intent = classify_intent(sched_prompt, &[]);
        assert_eq!(sched_intent, AiIntent::ProductivityQuery);
        assert_eq!(
            classify_complexity(sched_prompt, sched_intent, &[], IntelligenceMode::Auto),
            ResolvedMode::Balanced
        );

        // 5. Complex business planning -> Deep
        let deep_prompt = "Analyze my active projects and create a two-week execution strategy.";
        let deep_intent = classify_intent(deep_prompt, &[]);
        assert_eq!(
            classify_complexity(deep_prompt, deep_intent, &[], IntelligenceMode::Auto),
            ResolvedMode::Deep
        );

        // 6. Manual mode overrides Auto
        assert_eq!(
            classify_complexity("Hello", AiIntent::GeneralConversation, &[], IntelligenceMode::Deep),
            ResolvedMode::Deep
        );
        assert_eq!(
            classify_complexity(deep_prompt, deep_intent, &[], IntelligenceMode::Quick),
            ResolvedMode::Quick
        );

        // 7. Mode budgets match specification
        let q = budget_for_mode(ResolvedMode::Quick);
        assert_eq!((q.num_ctx, q.chat_num_predict, q.tool_num_predict, q.max_tool_rounds, q.timeout_secs), (4096, 1024, 1280, 2, 35));
        let b = budget_for_mode(ResolvedMode::Balanced);
        assert_eq!((b.num_ctx, b.chat_num_predict, b.tool_num_predict, b.max_tool_rounds, b.timeout_secs), (6144, 1024, 1536, 3, 60));
        let d = budget_for_mode(ResolvedMode::Deep);
        assert_eq!((d.num_ctx, d.chat_num_predict, d.tool_num_predict, d.max_tool_rounds, d.timeout_secs), (8192, 2048, 3072, 4, 120));

        // 8. File modifications remain proposal-gated (not autonomous)
        assert!(PROPOSAL_WRITE_TOOLS.contains(&"propose_create_file"));
        assert!(PROPOSAL_WRITE_TOOLS.contains(&"propose_delete_file"));

        // 9. Usage metrics v15 persist and query cleanly
        record_ai_usage_full(
            &conn,
            "req-m2",
            None,
            1,
            "qwen3:4b",
            Some(120),
            Some(45),
            "success",
            950,
            &AiUsageMetrics {
                intelligence_mode: "quick".into(),
                classify_ms: 1,
                context_ms: 2,
                ttft_ms: Some(320),
                tool_exec_ms: 4,
                retry_count: 0,
                thinking_tokens: Some(18),
                tool_call_count: 1,
                failure_reason: None,
            },
            chrono::Utc::now(),
        )
        .unwrap();
        let summary = get_ai_usage_summary(&conn, chrono::Local::now()).unwrap();
        assert_eq!(summary.recent_history[0].intelligence_mode, "quick");
        assert_eq!(summary.recent_history[0].ttft_ms, Some(320));
    }

    #[test]
    fn duration_events_v18_crud_and_google_transparency_mapping() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        init_connection(&conn).expect("init_connection");

        // All-day duration event: Dec 18 through Jan 5 inclusive => exclusive end 2027-01-06
        let vac = repository::create_event(
            &conn,
            CreateEventInput {
                title: "Winter Vacation".into(),
                description: Some("Family trip".into()),
                start_at: "2026-12-18".into(),
                end_at: Some("2027-01-06".into()),
                location: Some("Dubai".into()),
                event_type: Some("vacation".into()),
                event_kind: Some("duration".into()),
                availability: Some("out_of_office".into()),
                all_day: Some(true),
                project_id: None,
            },
        )
        .expect("create duration event");
        assert_eq!(vac.event_kind, "duration");
        assert_eq!(vac.availability, "out_of_office");
        assert!(vac.all_day);
        assert_eq!(vac.end_at.as_deref(), Some("2027-01-06"));

        // Timed multi-day event marked Free
        let free_ev = repository::create_event(
            &conn,
            CreateEventInput {
                title: "Open Sprint Window".into(),
                description: None,
                start_at: "2027-01-10T09:00:00".into(),
                end_at: Some("2027-01-12T17:00:00".into()),
                location: None,
                event_type: Some("availability".into()),
                event_kind: Some("duration".into()),
                availability: Some("free".into()),
                all_day: Some(false),
                project_id: None,
            },
        )
        .expect("create free duration event");
        assert_eq!(free_ev.availability, "free");
        assert!(!free_ev.all_day);

        // Edit availability to busy
        let edited = repository::update_event(
            &conn,
            crate::models::UpdateEventInput {
                id: free_ev.id.clone(),
                title: None,
                description: None,
                start_at: None,
                end_at: None,
                location: None,
                event_type: None,
                event_kind: Some("duration".into()),
                availability: Some("busy".into()),
                all_day: None,
                project_id: None,
            },
        )
        .expect("update duration event");
        assert_eq!(edited.availability, "busy");

        // Delete
        repository::delete_event(&conn, &edited.id).expect("delete duration event");
        assert!(repository::get_event(&conn, &edited.id).is_err());
    }
}
