use chrono::{Local, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::models::{
    ActivityLogEntry, AiConversation, AiMessage, AiOperationRecord, AiProposal, CalendarEvent,
    CreateEventInput,
    CreateMilestoneInput, CreateNoteInput, CreateProjectInput, CreateTaskInput,
    DashboardOverview, Note, Project, ProjectMilestone, SaveUserProfileInput, Task,
    UpdateEventInput, UpdateMilestoneInput, UpdateNoteInput, UpdateProjectInput, UpdateTaskInput,
    UserProfile,
};

fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

fn new_id(prefix: &str) -> String {
    format!("{prefix}-{}", Uuid::new_v4())
}

fn record_activity(
    conn: &Connection,
    action: &str,
    entity_type: &str,
    entity_title: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO activity_log (id, action, entity_type, entity_title, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![new_id("act"), action, entity_type, entity_title, now_iso()],
    )
    .map_err(|e| format!("Failed to record activity log: {e}"))?;
    Ok(())
}

// ============================================================================
// PROJECTS
// ============================================================================

fn validate_project_dates(start: &Option<String>, deadline: &Option<String>) -> Result<(), String> {
    if let (Some(s), Some(d)) = (start, deadline) {
        if !s.is_empty() && !d.is_empty() && d < s {
            return Err("Target deadline cannot be earlier than start date".into());
        }
    }
    Ok(())
}

fn validate_project_status(status: &str) -> Result<(), String> {
    match status {
        "Planning" | "Active" | "On Hold" | "Completed" => Ok(()),
        _ => Err(format!("Invalid project status '{status}'")),
    }
}

fn validate_priority(priority: &str) -> Result<(), String> {
    match priority {
        "low" | "normal" | "high" => Ok(()),
        _ => Err(format!("Invalid priority '{priority}'")),
    }
}

pub fn list_projects(conn: &Connection) -> Result<Vec<Project>, String> {
    let mut stmt = conn
        .prepare(
            "
            SELECT
                p.id,
                p.name,
                p.description,
                p.phase,
                p.status,
                p.priority,
                p.start_date,
                p.target_deadline,
                p.color,
                p.archived,
                (SELECT COUNT(*) FROM tasks t WHERE t.project_id = p.id) AS total_tasks,
                (SELECT COUNT(*) FROM tasks t WHERE t.project_id = p.id AND t.status = 'completed') AS completed_tasks,
                (SELECT COUNT(*) FROM project_milestones m WHERE m.project_id = p.id) AS total_milestones,
                (SELECT COUNT(*) FROM project_milestones m WHERE m.project_id = p.id AND m.completed = 1) AS completed_milestones,
                p.created_at,
                p.updated_at
            FROM projects p
            ORDER BY p.archived ASC, CASE WHEN p.status = 'Completed' THEN 1 ELSE 0 END ASC, p.updated_at DESC
            ",
        )
        .map_err(|e| format!("Failed to prepare list_projects query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            let status: String = row.get(4)?;
            let archived_int: i64 = row.get(9)?;
            let total_tasks: i64 = row.get(10)?;
            let completed_tasks: i64 = row.get(11)?;
            let total_milestones: i64 = row.get(12)?;
            let completed_milestones: i64 = row.get(13)?;

            let total_items = total_tasks + total_milestones;
            let completed_items = completed_tasks + completed_milestones;
            let progress = if status == "Completed" {
                100
            } else if total_items > 0 {
                (completed_items * 100) / total_items
            } else {
                0
            };

            Ok(Project {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                phase: row.get(3)?,
                status,
                priority: row.get(5)?,
                start_date: row.get(6)?,
                target_deadline: row.get(7)?,
                color: row.get(8)?,
                archived: archived_int != 0,
                total_tasks,
                completed_tasks,
                total_milestones,
                completed_milestones,
                progress,
                created_at: row.get(14)?,
                updated_at: row.get(15)?,
            })
        })
        .map_err(|e| format!("Failed to execute list_projects query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read project rows: {e}"))
}

pub fn get_project(conn: &Connection, id: &str) -> Result<Project, String> {
    list_projects(conn)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("Project '{id}' not found"))
}

pub fn create_project(conn: &Connection, input: CreateProjectInput) -> Result<Project, String> {
    let id = new_id("proj");
    let now = now_iso();
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err("Project name cannot be empty".into());
    }

    let duplicate: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM projects WHERE LOWER(name) = LOWER(?1))",
            params![name],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check duplicate project: {e}"))?;
    if duplicate {
        return Err(format!("A project named '{name}' already exists"));
    }

    let description = input.description.unwrap_or_default();
    let phase = input.phase.unwrap_or_else(|| "Planning".into());
    let status = input.status.unwrap_or_else(|| "Active".into());
    let priority = input.priority.unwrap_or_else(|| "normal".into());
    let color = input.color.unwrap_or_else(|| "#A9BCE1".into());
    let start_date = input.start_date.filter(|s| !s.trim().is_empty());
    let target_deadline = input.target_deadline.filter(|s| !s.trim().is_empty());

    validate_project_status(&status)?;
    validate_priority(&priority)?;
    validate_project_dates(&start_date, &target_deadline)?;

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute(
        "INSERT INTO projects (id, name, description, phase, status, priority, start_date, target_deadline, color, archived, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?10)",
        params![id, name, description, phase, status, priority, start_date, target_deadline, color, now],
    )
    .map_err(|e| format!("Failed to create project: {e}"))?;

    record_activity(&tx, "Created", "project", &name)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit project: {e}"))?;

    get_project(conn, &id)
}

pub fn update_project(conn: &Connection, input: UpdateProjectInput) -> Result<Project, String> {
    let existing = get_project(conn, &input.id)?;
    let name = input.name.map(|n| n.trim().to_string()).unwrap_or(existing.name.clone());
    if name.is_empty() {
        return Err("Project name cannot be empty".into());
    }

    if name.to_lowercase() != existing.name.to_lowercase() {
        let duplicate: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM projects WHERE id != ?1 AND LOWER(name) = LOWER(?2))",
                params![input.id, name],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to check duplicate project: {e}"))?;
        if duplicate {
            return Err(format!("A project named '{name}' already exists"));
        }
    }

    let description = input.description.unwrap_or(existing.description);
    let phase = input.phase.unwrap_or(existing.phase);
    let status = input.status.unwrap_or_else(|| existing.status.clone());
    let priority = input.priority.unwrap_or(existing.priority);
    let color = input.color.unwrap_or(existing.color);
    let archived = input.archived.unwrap_or(existing.archived);
    let start_date = input
        .start_date
        .unwrap_or(existing.start_date)
        .filter(|s| !s.trim().is_empty());
    let target_deadline = input
        .target_deadline
        .unwrap_or(existing.target_deadline)
        .filter(|s| !s.trim().is_empty());

    validate_project_status(&status)?;
    validate_priority(&priority)?;
    validate_project_dates(&start_date, &target_deadline)?;

    let now = now_iso();
    let action = if archived && !existing.archived {
        "Archived"
    } else if !archived && existing.archived {
        "Restored"
    } else if status == "Completed" && existing.status != "Completed" {
        "Completed"
    } else if status != "Completed" && existing.status == "Completed" {
        "Reopened"
    } else {
        "Updated"
    };

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute(
        "UPDATE projects SET name = ?1, description = ?2, phase = ?3, status = ?4, priority = ?5, start_date = ?6, target_deadline = ?7, color = ?8, archived = ?9, updated_at = ?10 WHERE id = ?11",
        params![
            name,
            description,
            phase,
            status,
            priority,
            start_date,
            target_deadline,
            color,
            if archived { 1 } else { 0 },
            now,
            input.id
        ],
    )
    .map_err(|e| format!("Failed to update project: {e}"))?;

    record_activity(&tx, action, "project", &name)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit project update: {e}"))?;

    get_project(conn, &input.id)
}

pub fn delete_project(conn: &Connection, id: &str) -> Result<(), String> {
    let existing = get_project(conn, id)?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute("DELETE FROM projects WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete project: {e}"))?;
    record_activity(&tx, "Deleted", "project", &existing.name)?;

    tx.commit()
        .map_err(|e| format!("Failed to commit project deletion: {e}"))?;
    Ok(())
}

// ============================================================================
// PROJECT MILESTONES
// ============================================================================

pub fn list_milestones(
    conn: &Connection,
    project_id: Option<&str>,
) -> Result<Vec<ProjectMilestone>, String> {
    let sql = if project_id.is_some() {
        "SELECT id, project_id, title, completed, due_at, sort_order, created_at, updated_at FROM project_milestones WHERE project_id = ?1 ORDER BY sort_order ASC, created_at ASC"
    } else {
        "SELECT id, project_id, title, completed, due_at, sort_order, created_at, updated_at FROM project_milestones ORDER BY project_id ASC, sort_order ASC, created_at ASC"
    };

    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| format!("Failed to prepare list_milestones query: {e}"))?;

    let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<ProjectMilestone> {
        let completed_int: i64 = row.get(3)?;
        Ok(ProjectMilestone {
            id: row.get(0)?,
            project_id: row.get(1)?,
            title: row.get(2)?,
            completed: completed_int != 0,
            due_at: row.get(4)?,
            sort_order: row.get(5)?,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
        })
    };

    let rows = match project_id {
        Some(pid) => stmt.query_map(params![pid], map_row),
        None => stmt.query_map([], map_row),
    }
    .map_err(|e| format!("Failed to execute list_milestones query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read milestone rows: {e}"))
}

pub fn get_milestone(conn: &Connection, id: &str) -> Result<ProjectMilestone, String> {
    conn.query_row(
        "SELECT id, project_id, title, completed, due_at, sort_order, created_at, updated_at FROM project_milestones WHERE id = ?1",
        params![id],
        |row| {
            let completed_int: i64 = row.get(3)?;
            Ok(ProjectMilestone {
                id: row.get(0)?,
                project_id: row.get(1)?,
                title: row.get(2)?,
                completed: completed_int != 0,
                due_at: row.get(4)?,
                sort_order: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("Failed to query milestone: {e}"))?
    .ok_or_else(|| format!("Milestone '{id}' not found"))
}

pub fn create_milestone(
    conn: &Connection,
    input: CreateMilestoneInput,
) -> Result<ProjectMilestone, String> {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err("Milestone title cannot be empty".into());
    }
    // Verify parent project exists
    let _ = get_project(conn, &input.project_id)?;

    let duplicate: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM project_milestones WHERE project_id = ?1 AND LOWER(title) = LOWER(?2))",
            params![input.project_id, title],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to check duplicate milestone: {e}"))?;

    if duplicate {
        return Err(format!("Milestone '{title}' already exists in this project"));
    }

    let id = new_id("ms");
    let now = now_iso();
    let sort_order = input.sort_order.unwrap_or_else(|| {
        conn.query_row(
            "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM project_milestones WHERE project_id = ?1",
            params![input.project_id],
            |row| row.get(0),
        )
        .unwrap_or(0)
    });

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute(
        "INSERT INTO project_milestones (id, project_id, title, completed, due_at, sort_order, created_at, updated_at) VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6, ?6)",
        params![id, input.project_id, title, input.due_at, sort_order, now],
    )
    .map_err(|e| format!("Failed to create milestone: {e}"))?;

    record_activity(&tx, "Created", "milestone", &title)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit milestone: {e}"))?;

    get_milestone(conn, &id)
}

pub fn update_milestone(
    conn: &Connection,
    input: UpdateMilestoneInput,
) -> Result<ProjectMilestone, String> {
    let existing = get_milestone(conn, &input.id)?;
    let title = input.title.map(|t| t.trim().to_string()).unwrap_or(existing.title);
    if title.is_empty() {
        return Err("Milestone title cannot be empty".into());
    }
    let completed = input.completed.unwrap_or(existing.completed);
    let due_at = input.due_at.unwrap_or(existing.due_at);
    let sort_order = input.sort_order.unwrap_or(existing.sort_order);
    let now = now_iso();

    let action = if completed && !existing.completed {
        "Completed"
    } else if !completed && existing.completed {
        "Reopened"
    } else {
        "Updated"
    };

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute(
        "UPDATE project_milestones SET title = ?1, completed = ?2, due_at = ?3, sort_order = ?4, updated_at = ?5 WHERE id = ?6",
        params![title, if completed { 1 } else { 0 }, due_at, sort_order, now, input.id],
    )
    .map_err(|e| format!("Failed to update milestone: {e}"))?;

    record_activity(&tx, action, "milestone", &title)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit milestone update: {e}"))?;

    get_milestone(conn, &input.id)
}

pub fn delete_milestone(conn: &Connection, id: &str) -> Result<(), String> {
    let existing = get_milestone(conn, id)?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute("DELETE FROM project_milestones WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete milestone: {e}"))?;
    record_activity(&tx, "Deleted", "milestone", &existing.title)?;

    tx.commit()
        .map_err(|e| format!("Failed to commit milestone deletion: {e}"))?;
    Ok(())
}

pub fn reorder_milestones(
    conn: &Connection,
    project_id: &str,
    ordered_ids: Vec<String>,
) -> Result<Vec<ProjectMilestone>, String> {
    let _ = get_project(conn, project_id)?;
    let now = now_iso();

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin reorder transaction: {e}"))?;

    for (idx, milestone_id) in ordered_ids.iter().enumerate() {
        tx.execute(
            "UPDATE project_milestones SET sort_order = ?1, updated_at = ?2 WHERE id = ?3 AND project_id = ?4",
            params![idx as i64, now, milestone_id, project_id],
        )
        .map_err(|e| format!("Failed to reorder milestone '{milestone_id}': {e}"))?;
    }

    tx.commit()
        .map_err(|e| format!("Failed to commit milestone reorder: {e}"))?;

    list_milestones(conn, Some(project_id))
}

// ============================================================================
// TASKS
// ============================================================================

fn validate_task_status(status: &str) -> Result<(), String> {
    match status {
        "pending" | "in_progress" | "completed" => Ok(()),
        _ => Err(format!("Invalid task status '{status}'")),
    }
}

pub fn list_tasks(conn: &Connection) -> Result<Vec<Task>, String> {
    let mut stmt = conn
        .prepare(
            "
            SELECT
                t.id,
                t.project_id,
                p.name AS project_name,
                t.title,
                t.description,
                t.category,
                t.priority,
                t.status,
                t.due_at,
                t.completed_at,
                t.created_at,
                t.updated_at
            FROM tasks t
            LEFT JOIN projects p ON p.id = t.project_id
            WHERE t.deleted_at IS NULL
            ORDER BY
                CASE WHEN t.status = 'completed' THEN 1 ELSE 0 END ASC,
                CASE WHEN t.due_at IS NULL THEN 1 ELSE 0 END ASC,
                t.due_at ASC,
                t.updated_at DESC
            ",
        )
        .map_err(|e| format!("Failed to prepare list_tasks query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok(Task {
                id: row.get(0)?,
                project_id: row.get(1)?,
                project_name: row.get(2)?,
                title: row.get(3)?,
                description: row.get(4)?,
                category: row.get(5)?,
                priority: row.get(6)?,
                status: row.get(7)?,
                due_at: row.get(8)?,
                completed_at: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })
        .map_err(|e| format!("Failed to execute list_tasks query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read task rows: {e}"))
}

pub fn get_task(conn: &Connection, id: &str) -> Result<Task, String> {
    list_tasks(conn)?
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| format!("Task '{id}' not found"))
}

pub fn create_task(conn: &Connection, input: CreateTaskInput) -> Result<Task, String> {
    let id = new_id("task");
    let now = now_iso();
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err("Task title cannot be empty".into());
    }
    let project_id = input.project_id.filter(|p| !p.trim().is_empty());
    if let Some(ref pid) = project_id {
        let _ = get_project(conn, pid)?;
    }

    let description = input.description.unwrap_or_default();
    let category = input
        .category
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "Personal".into());
    let priority = input.priority.unwrap_or_else(|| "normal".into());
    validate_priority(&priority)?;
    let due_at = input.due_at.filter(|d| !d.trim().is_empty());

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute(
        "INSERT INTO tasks (id, project_id, title, description, category, priority, status, due_at, completed_at, sync_state, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, NULL, 'pending_push', ?8, ?8)",
        params![id, project_id, title, description, category, priority, due_at, now],
    )
    .map_err(|e| format!("Failed to create task: {e}"))?;

    record_activity(&tx, "Created", "task", &title)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit task: {e}"))?;

    get_task(conn, &id)
}

pub fn update_task(conn: &Connection, input: UpdateTaskInput) -> Result<Task, String> {
    let existing = get_task(conn, &input.id)?;
    let title = input.title.map(|t| t.trim().to_string()).unwrap_or(existing.title);
    if title.is_empty() {
        return Err("Task title cannot be empty".into());
    }
    let project_id = input
        .project_id
        .unwrap_or(existing.project_id)
        .filter(|p| !p.trim().is_empty());
    if let Some(ref pid) = project_id {
        let _ = get_project(conn, pid)?;
    }

    let description = input.description.unwrap_or(existing.description);
    let category = input
        .category
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .unwrap_or(existing.category);
    let priority = input.priority.unwrap_or(existing.priority);
    let status = input.status.unwrap_or_else(|| existing.status.clone());
    validate_priority(&priority)?;
    validate_task_status(&status)?;

    let due_at = input
        .due_at
        .unwrap_or(existing.due_at)
        .filter(|d| !d.trim().is_empty());
    let now = now_iso();

    let completed_at = if status == "completed" && existing.status != "completed" {
        Some(now.clone())
    } else if status != "completed" {
        None
    } else {
        existing.completed_at
    };

    let action = if status == "completed" && existing.status != "completed" {
        "Completed"
    } else if status != "completed" && existing.status == "completed" {
        "Reopened"
    } else if status == "in_progress" && existing.status == "pending" {
        "Started"
    } else {
        "Updated"
    };

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute(
        "UPDATE tasks SET project_id = ?1, title = ?2, description = ?3, category = ?4, priority = ?5, status = ?6, due_at = ?7, completed_at = ?8, sync_state = 'pending_push', updated_at = ?9 WHERE id = ?10",
        params![project_id, title, description, category, priority, status, due_at, completed_at, now, input.id],
    )
    .map_err(|e| format!("Failed to update task: {e}"))?;

    record_activity(&tx, action, "task", &title)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit task update: {e}"))?;

    get_task(conn, &input.id)
}

pub fn delete_task(conn: &Connection, id: &str) -> Result<(), String> {
    let existing = get_task(conn, id)?;
    let has_external: bool = conn
        .query_row(
            "SELECT external_id IS NOT NULL FROM tasks WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .unwrap_or(false);
    let now = now_iso();

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    if has_external {
        tx.execute(
            "UPDATE tasks SET deleted_at = ?1, sync_state = 'pending_delete', updated_at = ?1 WHERE id = ?2",
            params![now, id],
        )
        .map_err(|e| format!("Failed to soft-delete task: {e}"))?;
    } else {
        tx.execute("DELETE FROM tasks WHERE id = ?1", params![id])
            .map_err(|e| format!("Failed to delete task: {e}"))?;
    }
    record_activity(&tx, "Deleted", "task", &existing.title)?;

    tx.commit()
        .map_err(|e| format!("Failed to commit task deletion: {e}"))?;
    Ok(())
}

/// Soft-deletes any task (local or Google-synced) so it can be recovered via Undo.
pub fn soft_delete_task(conn: &Connection, id: &str) -> Result<Task, String> {
    let existing = get_task(conn, id)?;
    let has_external: bool = conn
        .query_row(
            "SELECT external_id IS NOT NULL FROM tasks WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .unwrap_or(false);
    let now = now_iso();
    let next_sync = if has_external { "pending_delete" } else { "local_only" };

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin soft-delete transaction: {e}"))?;
    tx.execute(
        "UPDATE tasks SET deleted_at = ?1, sync_state = ?2, updated_at = ?1 WHERE id = ?3",
        params![now, next_sync, id],
    )
    .map_err(|e| format!("Failed to soft-delete task: {e}"))?;
    record_activity(&tx, "Deleted", "task", &existing.title)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit task soft-delete: {e}"))?;
    Ok(existing)
}

pub fn restore_task(conn: &Connection, id: &str) -> Result<Task, String> {
    let has_external: bool = conn
        .query_row(
            "SELECT external_id IS NOT NULL FROM tasks WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed to check task for restore: {e}"))?
        .ok_or_else(|| format!("Task '{id}' not found"))?;
    let now = now_iso();
    let next_sync = if has_external { "pending_push" } else { "local_only" };

    conn.execute(
        "UPDATE tasks SET deleted_at = NULL, sync_state = ?1, updated_at = ?2 WHERE id = ?3",
        params![next_sync, now, id],
    )
    .map_err(|e| format!("Failed to restore task: {e}"))?;
    let restored = get_task(conn, id)?;
    record_activity(conn, "Restored", "task", &restored.title)?;
    Ok(restored)
}

// ============================================================================
// CALENDAR EVENTS
// ============================================================================

pub fn list_events(conn: &Connection) -> Result<Vec<CalendarEvent>, String> {
    let mut stmt = conn
        .prepare(
            "
            SELECT id, title, description, start_at, end_at, location, event_type, event_kind, availability, all_day, project_id, created_at, updated_at
            FROM calendar_events
            WHERE deleted_at IS NULL
            ORDER BY start_at ASC
            ",
        )
        .map_err(|e| format!("Failed to prepare list_events query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            let all_day_int: i64 = row.get(9)?;
            Ok(CalendarEvent {
                id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                start_at: row.get(3)?,
                end_at: row.get(4)?,
                location: row.get(5)?,
                event_type: row.get(6)?,
                event_kind: row.get::<_, String>(7).unwrap_or_else(|_| "single".into()),
                availability: row.get::<_, String>(8).unwrap_or_else(|_| "busy".into()),
                all_day: all_day_int != 0,
                project_id: row.get(10)?,
                created_at: row.get(11)?,
                updated_at: row.get(12)?,
            })
        })
        .map_err(|e| format!("Failed to execute list_events query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read event rows: {e}"))
}

pub fn get_event(conn: &Connection, id: &str) -> Result<CalendarEvent, String> {
    conn.query_row(
        "SELECT id, title, description, start_at, end_at, location, event_type, event_kind, availability, all_day, project_id, created_at, updated_at FROM calendar_events WHERE id = ?1 AND deleted_at IS NULL",
        params![id],
        |row| {
            let all_day_int: i64 = row.get(9)?;
            Ok(CalendarEvent {
                id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                start_at: row.get(3)?,
                end_at: row.get(4)?,
                location: row.get(5)?,
                event_type: row.get(6)?,
                event_kind: row.get::<_, String>(7).unwrap_or_else(|_| "single".into()),
                availability: row.get::<_, String>(8).unwrap_or_else(|_| "busy".into()),
                all_day: all_day_int != 0,
                project_id: row.get(10)?,
                created_at: row.get(11)?,
                updated_at: row.get(12)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("Failed to query event: {e}"))?
    .ok_or_else(|| format!("Event '{id}' not found"))
}

fn validate_event_type(event_type: &str) -> Result<(), String> {
    match event_type {
        "meeting" | "lecture" | "focus" | "reminder" | "vacation" | "leave" | "travel" | "exam" | "availability" => Ok(()),
        _ => Err(format!("Invalid event type '{event_type}'")),
    }
}

fn validate_event_kind(event_kind: &str) -> Result<(), String> {
    match event_kind {
        "single" | "duration" => Ok(()),
        _ => Err(format!("Invalid event kind '{event_kind}'")),
    }
}

fn validate_availability(availability: &str) -> Result<(), String> {
    match availability {
        "busy" | "free" | "out_of_office" => Ok(()),
        _ => Err(format!("Invalid availability '{availability}'")),
    }
}

fn validate_event_times(start_at: &str, end_at: &Option<String>) -> Result<(), String> {
    if start_at.trim().is_empty() {
        return Err("Event start time cannot be empty".into());
    }
    if let Some(end) = end_at {
        if !end.trim().is_empty() && end.as_str() < start_at {
            return Err("Event end time cannot be earlier than start time".into());
        }
    }
    Ok(())
}

pub fn create_event(conn: &Connection, input: CreateEventInput) -> Result<CalendarEvent, String> {
    let id = new_id("evt");
    let now = now_iso();
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err("Event title cannot be empty".into());
    }
    let project_id = input.project_id.filter(|p| !p.trim().is_empty());
    if let Some(ref pid) = project_id {
        let _ = get_project(conn, pid)?;
    }

    let description = input.description.unwrap_or_default();
    let location = input.location.unwrap_or_default();
    let event_type = input.event_type.unwrap_or_else(|| "meeting".into());
    validate_event_type(&event_type)?;
    let event_kind = input.event_kind.unwrap_or_else(|| "single".into());
    validate_event_kind(&event_kind)?;
    let availability = input.availability.unwrap_or_else(|| "busy".into());
    validate_availability(&availability)?;
    let start_at = input.start_at.trim().to_string();
    let end_at = input.end_at.filter(|e| !e.trim().is_empty());
    validate_event_times(&start_at, &end_at)?;

    let all_day = match input.all_day {
        Some(flag) => if flag { 1 } else { 0 },
        None => if !start_at.contains('T') { 1 } else { 0 },
    };

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute(
        "INSERT INTO calendar_events (id, title, description, start_at, end_at, location, event_type, event_kind, availability, project_id, all_day, sync_state, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'pending_push', ?12, ?12)",
        params![id, title, description, start_at, end_at, location, event_type, event_kind, availability, project_id, all_day, now],
    )
    .map_err(|e| format!("Failed to create event: {e}"))?;

    record_activity(&tx, "Scheduled", "event", &title)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit event: {e}"))?;

    get_event(conn, &id)
}

pub fn update_event(conn: &Connection, input: UpdateEventInput) -> Result<CalendarEvent, String> {
    let existing = get_event(conn, &input.id)?;
    let title = input.title.map(|t| t.trim().to_string()).unwrap_or(existing.title);
    if title.is_empty() {
        return Err("Event title cannot be empty".into());
    }
    let project_id = input
        .project_id
        .unwrap_or(existing.project_id)
        .filter(|p| !p.trim().is_empty());
    if let Some(ref pid) = project_id {
        let _ = get_project(conn, pid)?;
    }

    let description = input.description.unwrap_or(existing.description);
    let start_at = input
        .start_at
        .map(|s| s.trim().to_string())
        .unwrap_or(existing.start_at);
    let end_at = input
        .end_at
        .unwrap_or(existing.end_at)
        .filter(|e| !e.trim().is_empty());
    let location = input.location.unwrap_or(existing.location);
    let event_type = input.event_type.unwrap_or(existing.event_type);
    validate_event_type(&event_type)?;
    let event_kind = input.event_kind.unwrap_or(existing.event_kind);
    validate_event_kind(&event_kind)?;
    let availability = input.availability.unwrap_or(existing.availability);
    validate_availability(&availability)?;
    validate_event_times(&start_at, &end_at)?;
    let now = now_iso();

    let all_day = match input.all_day {
        Some(flag) => if flag { 1 } else { 0 },
        None => if !start_at.contains('T') { 1 } else { 0 },
    };

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute(
        "UPDATE calendar_events SET title = ?1, description = ?2, start_at = ?3, end_at = ?4, location = ?5, event_type = ?6, event_kind = ?7, availability = ?8, project_id = ?9, all_day = ?10, sync_state = 'pending_push', updated_at = ?11 WHERE id = ?12",
        params![title, description, start_at, end_at, location, event_type, event_kind, availability, project_id, all_day, now, input.id],
    )
    .map_err(|e| format!("Failed to update event: {e}"))?;

    record_activity(&tx, "Updated", "event", &title)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit event update: {e}"))?;

    get_event(conn, &input.id)
}

pub fn delete_event(conn: &Connection, id: &str) -> Result<(), String> {
    let existing = get_event(conn, id)?;
    let has_external: bool = conn
        .query_row(
            "SELECT external_id IS NOT NULL FROM calendar_events WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .unwrap_or(false);
    let now = now_iso();

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    if has_external {
        tx.execute(
            "UPDATE calendar_events SET deleted_at = ?1, sync_state = 'pending_delete', updated_at = ?1 WHERE id = ?2",
            params![now, id],
        )
        .map_err(|e| format!("Failed to soft-delete event: {e}"))?;
    } else {
        tx.execute("DELETE FROM calendar_events WHERE id = ?1", params![id])
            .map_err(|e| format!("Failed to delete event: {e}"))?;
    }
    record_activity(&tx, "Deleted", "event", &existing.title)?;

    tx.commit()
        .map_err(|e| format!("Failed to commit event deletion: {e}"))?;
    Ok(())
}

/// Soft-deletes any calendar event (local or Google-synced) so it can be recovered via Undo.
pub fn soft_delete_event(conn: &Connection, id: &str) -> Result<CalendarEvent, String> {
    let existing = get_event(conn, id)?;
    let has_external: bool = conn
        .query_row(
            "SELECT external_id IS NOT NULL FROM calendar_events WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .unwrap_or(false);
    let now = now_iso();
    let next_sync = if has_external { "pending_delete" } else { "local_only" };

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin event soft-delete transaction: {e}"))?;
    tx.execute(
        "UPDATE calendar_events SET deleted_at = ?1, sync_state = ?2, updated_at = ?1 WHERE id = ?3",
        params![now, next_sync, id],
    )
    .map_err(|e| format!("Failed to soft-delete event: {e}"))?;
    record_activity(&tx, "Deleted", "event", &existing.title)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit event soft-delete: {e}"))?;
    Ok(existing)
}

pub fn restore_event(conn: &Connection, id: &str) -> Result<CalendarEvent, String> {
    let has_external: bool = conn
        .query_row(
            "SELECT external_id IS NOT NULL FROM calendar_events WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed to check event for restore: {e}"))?
        .ok_or_else(|| format!("Event '{id}' not found"))?;
    let now = now_iso();
    let next_sync = if has_external { "pending_push" } else { "local_only" };

    conn.execute(
        "UPDATE calendar_events SET deleted_at = NULL, sync_state = ?1, updated_at = ?2 WHERE id = ?3",
        params![next_sync, now, id],
    )
    .map_err(|e| format!("Failed to restore event: {e}"))?;
    let restored = get_event(conn, id)?;
    record_activity(conn, "Restored", "event", &restored.title)?;
    Ok(restored)
}

// ============================================================================
// NOTES
// ============================================================================

pub fn list_notes(conn: &Connection) -> Result<Vec<Note>, String> {
    let mut stmt = conn
        .prepare(
            "
            SELECT id, title, content, folder, pinned, project_id, created_at, updated_at
            FROM notes
            WHERE deleted_at IS NULL
            ORDER BY pinned DESC, updated_at DESC
            ",
        )
        .map_err(|e| format!("Failed to prepare list_notes query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            let pinned_int: i64 = row.get(4)?;
            Ok(Note {
                id: row.get(0)?,
                title: row.get(1)?,
                content: row.get(2)?,
                folder: row.get(3)?,
                pinned: pinned_int != 0,
                project_id: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        })
        .map_err(|e| format!("Failed to execute list_notes query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read note rows: {e}"))
}

pub fn get_note(conn: &Connection, id: &str) -> Result<Note, String> {
    conn.query_row(
        "SELECT id, title, content, folder, pinned, project_id, created_at, updated_at FROM notes WHERE id = ?1 AND deleted_at IS NULL",
        params![id],
        |row| {
            let pinned_int: i64 = row.get(4)?;
            Ok(Note {
                id: row.get(0)?,
                title: row.get(1)?,
                content: row.get(2)?,
                folder: row.get(3)?,
                pinned: pinned_int != 0,
                project_id: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("Failed to query note: {e}"))?
    .ok_or_else(|| format!("Note '{id}' not found"))
}

pub fn create_note(conn: &Connection, input: CreateNoteInput) -> Result<Note, String> {
    let id = new_id("note");
    let now = now_iso();
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err("Note title cannot be empty".into());
    }
    let project_id = input.project_id.filter(|p| !p.trim().is_empty());
    if let Some(ref pid) = project_id {
        let _ = get_project(conn, pid)?;
    }

    let content = input.content.unwrap_or_default();
    let folder = input
        .folder
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| "General".into());
    let pinned = if input.pinned.unwrap_or(false) { 1 } else { 0 };

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute(
        "INSERT INTO notes (id, title, content, folder, pinned, project_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![id, title, content, folder, pinned, project_id, now],
    )
    .map_err(|e| format!("Failed to create note: {e}"))?;

    record_activity(&tx, "Created", "note", &title)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit note: {e}"))?;

    get_note(conn, &id)
}

pub fn update_note(conn: &Connection, input: UpdateNoteInput) -> Result<Note, String> {
    let existing = get_note(conn, &input.id)?;
    let title = input.title.map(|t| t.trim().to_string()).unwrap_or(existing.title);
    if title.is_empty() {
        return Err("Note title cannot be empty".into());
    }
    let project_id = input
        .project_id
        .unwrap_or(existing.project_id)
        .filter(|p| !p.trim().is_empty());
    if let Some(ref pid) = project_id {
        let _ = get_project(conn, pid)?;
    }

    let content = input.content.unwrap_or(existing.content);
    let folder = input
        .folder
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty())
        .unwrap_or(existing.folder);
    let next_pinned = input.pinned.unwrap_or(existing.pinned);
    let pinned = if next_pinned { 1 } else { 0 };
    let now = now_iso();

    let action = if next_pinned && !existing.pinned {
        "Pinned"
    } else if !next_pinned && existing.pinned {
        "Unpinned"
    } else {
        "Updated"
    };

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute(
        "UPDATE notes SET title = ?1, content = ?2, folder = ?3, pinned = ?4, project_id = ?5, updated_at = ?6 WHERE id = ?7",
        params![title, content, folder, pinned, project_id, now, input.id],
    )
    .map_err(|e| format!("Failed to update note: {e}"))?;

    record_activity(&tx, action, "note", &title)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit note update: {e}"))?;

    get_note(conn, &input.id)
}

pub fn delete_note(conn: &Connection, id: &str) -> Result<(), String> {
    let existing = get_note(conn, id)?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin transaction: {e}"))?;

    tx.execute("DELETE FROM notes WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete note: {e}"))?;
    let _ = crate::ai::memory::mark_note_source_unavailable(&tx, id);
    record_activity(&tx, "Deleted", "note", &existing.title)?;

    tx.commit()
        .map_err(|e| format!("Failed to commit note deletion: {e}"))?;
    Ok(())
}

pub fn soft_delete_note(conn: &Connection, id: &str) -> Result<Note, String> {
    let existing = get_note(conn, id)?;
    let now = now_iso();
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin note soft-delete transaction: {e}"))?;
    tx.execute(
        "UPDATE notes SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2",
        params![now, id],
    )
    .map_err(|e| format!("Failed to soft-delete note: {e}"))?;
    record_activity(&tx, "Deleted", "note", &existing.title)?;
    tx.commit()
        .map_err(|e| format!("Failed to commit note soft-delete: {e}"))?;
    Ok(existing)
}

pub fn restore_note(conn: &Connection, id: &str) -> Result<Note, String> {
    let exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM notes WHERE id = ?1)",
            params![id],
            |r| r.get(0),
        )
        .map_err(|e| format!("Failed to check note for restore: {e}"))?;
    if !exists {
        return Err(format!("Note '{id}' not found"));
    }
    let now = now_iso();
    conn.execute(
        "UPDATE notes SET deleted_at = NULL, updated_at = ?1 WHERE id = ?2",
        params![now, id],
    )
    .map_err(|e| format!("Failed to restore note: {e}"))?;
    let restored = get_note(conn, id)?;
    record_activity(conn, "Restored", "note", &restored.title)?;
    Ok(restored)
}

// ============================================================================
// ACTIVITY LOG & DASHBOARD OVERVIEW
// ============================================================================

pub fn list_activity(conn: &Connection, limit: i64) -> Result<Vec<ActivityLogEntry>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, action, entity_type, entity_title, created_at FROM activity_log ORDER BY created_at DESC LIMIT ?1",
        )
        .map_err(|e| format!("Failed to prepare list_activity query: {e}"))?;

    let rows = stmt
        .query_map(params![limit], |row| {
            Ok(ActivityLogEntry {
                id: row.get(0)?,
                action: row.get(1)?,
                entity_type: row.get(2)?,
                entity_title: row.get(3)?,
                created_at: row.get(4)?,
            })
        })
        .map_err(|e| format!("Failed to execute list_activity query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read activity rows: {e}"))
}

pub fn get_dashboard_overview(conn: &Connection) -> Result<DashboardOverview, String> {
    let today_prefix = Local::now().format("%Y-%m-%d").to_string();

    let tasks = list_tasks(conn)?;
    let projects = list_projects(conn)?;
    let all_events = list_events(conn)?;
    let recent_activity = list_activity(conn, 10)?;

    let pending_works: Vec<Task> = tasks
        .iter()
        .filter(|t| t.status != "completed")
        .cloned()
        .collect();

    let pending_tasks_count = pending_works.len() as i64;
    let deadlines_today = pending_works
        .iter()
        .filter(|t| {
            t.due_at
                .as_deref()
                .map(|d| d.starts_with(&today_prefix))
                .unwrap_or(false)
        })
        .count() as i64;

    let today_events: Vec<CalendarEvent> = all_events
        .into_iter()
        .filter(|e| e.start_at.starts_with(&today_prefix))
        .collect();
    let meetings_today = today_events.len() as i64;

    Ok(DashboardOverview {
        deadlines_today,
        pending_tasks_count,
        meetings_today,
        pending_works,
        today_events,
        recent_activity,
        tasks,
        projects,
    })
}

// ============================================================================
// AI CONVERSATIONS & MESSAGES
// ============================================================================

pub fn list_ai_conversations(conn: &Connection) -> Result<Vec<AiConversation>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, title, model, pinned, created_at, updated_at
             FROM ai_conversations
             ORDER BY pinned DESC, updated_at DESC",
        )
        .map_err(|e| format!("Failed to prepare list_ai_conversations query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            let pinned_int: i64 = row.get(3)?;
            Ok(AiConversation {
                id: row.get(0)?,
                title: row.get(1)?,
                model: row.get(2)?,
                pinned: pinned_int != 0,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })
        .map_err(|e| format!("Failed to execute list_ai_conversations query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read conversation rows: {e}"))
}

pub fn get_ai_conversation(conn: &Connection, id: &str) -> Result<AiConversation, String> {
    conn.query_row(
        "SELECT id, title, model, pinned, created_at, updated_at FROM ai_conversations WHERE id = ?1",
        params![id],
        |row| {
            let pinned_int: i64 = row.get(3)?;
            Ok(AiConversation {
                id: row.get(0)?,
                title: row.get(1)?,
                model: row.get(2)?,
                pinned: pinned_int != 0,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("Failed to query conversation: {e}"))?
    .ok_or_else(|| format!("Conversation '{id}' not found"))
}

pub fn pin_ai_conversation(
    conn: &Connection,
    id: &str,
    pinned: bool,
) -> Result<AiConversation, String> {
    let _ = get_ai_conversation(conn, id)?;
    let pinned_int: i64 = if pinned { 1 } else { 0 };
    conn.execute(
        "UPDATE ai_conversations SET pinned = ?1 WHERE id = ?2",
        params![pinned_int, id],
    )
    .map_err(|e| format!("Failed to update conversation pin state: {e}"))?;
    get_ai_conversation(conn, id)
}

pub fn search_ai_conversations(
    conn: &Connection,
    query: &str,
) -> Result<Vec<AiConversation>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return list_ai_conversations(conn);
    }
    let pattern = format!("%{}%", trimmed.to_lowercase());
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT c.id, c.title, c.model, c.pinned, c.created_at, c.updated_at
             FROM ai_conversations c
             LEFT JOIN ai_messages m ON m.conversation_id = c.id
             WHERE LOWER(c.title) LIKE ?1 OR LOWER(COALESCE(m.content, '')) LIKE ?1
             ORDER BY c.pinned DESC, c.updated_at DESC",
        )
        .map_err(|e| format!("Failed to prepare search_ai_conversations query: {e}"))?;

    let rows = stmt
        .query_map(params![pattern], |row| {
            let pinned_int: i64 = row.get(3)?;
            Ok(AiConversation {
                id: row.get(0)?,
                title: row.get(1)?,
                model: row.get(2)?,
                pinned: pinned_int != 0,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })
        .map_err(|e| format!("Failed to execute search_ai_conversations query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read searched conversation rows: {e}"))
}

pub fn create_ai_conversation(
    conn: &Connection,
    title: Option<&str>,
    model: Option<&str>,
) -> Result<AiConversation, String> {
    let id = new_id("conv");
    let now = now_iso();
    let title = title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "New Conversation".into());
    let model = model
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| crate::ai::DEFAULT_FAST_MODEL.into());

    conn.execute(
        "INSERT INTO ai_conversations (id, title, model, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![id, title, model, now],
    )
    .map_err(|e| format!("Failed to create conversation: {e}"))?;

    get_ai_conversation(conn, &id)
}

pub fn get_ai_messages(conn: &Connection, conversation_id: &str) -> Result<Vec<AiMessage>, String> {
    let _ = get_ai_conversation(conn, conversation_id)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, conversation_id, role, content, model, parent_message_id, created_at FROM ai_messages WHERE conversation_id = ?1 ORDER BY created_at ASC",
        )
        .map_err(|e| format!("Failed to prepare get_ai_messages query: {e}"))?;

    let rows = stmt
        .query_map(params![conversation_id], |row| {
            Ok(AiMessage {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                role: row.get(2)?,
                content: row.get(3)?,
                model: row.get(4)?,
                parent_message_id: row.get(5)?,
                created_at: row.get(6)?,
            })
        })
        .map_err(|e| format!("Failed to execute get_ai_messages query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read message rows: {e}"))
}

pub fn append_ai_message(
    conn: &Connection,
    conversation_id: &str,
    role: &str,
    content: &str,
    model: Option<&str>,
) -> Result<AiMessage, String> {
    append_ai_message_with_parent(conn, conversation_id, role, content, model, None)
}

pub fn append_ai_message_with_parent(
    conn: &Connection,
    conversation_id: &str,
    role: &str,
    content: &str,
    model: Option<&str>,
    parent_message_id: Option<&str>,
) -> Result<AiMessage, String> {
    match role {
        "system" | "user" | "assistant" => {}
        _ => return Err(format!("Invalid AI message role '{role}'")),
    }
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err("Message content cannot be empty".into());
    }
    let _ = get_ai_conversation(conn, conversation_id)?;

    let id = new_id("msg");
    let now = now_iso();
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Failed to begin message transaction: {e}"))?;

    tx.execute(
        "INSERT INTO ai_messages (id, conversation_id, role, content, model, parent_message_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, conversation_id, role, trimmed, model, parent_message_id, now],
    )
    .map_err(|e| format!("Failed to insert message: {e}"))?;

    tx.execute(
        "UPDATE ai_conversations SET updated_at = ?1 WHERE id = ?2",
        params![now, conversation_id],
    )
    .map_err(|e| format!("Failed to update conversation timestamp: {e}"))?;

    tx.commit()
        .map_err(|e| format!("Failed to commit message: {e}"))?;

    Ok(AiMessage {
        id,
        conversation_id: conversation_id.to_string(),
        role: role.to_string(),
        content: trimmed.to_string(),
        model: model.map(|m| m.to_string()),
        parent_message_id: parent_message_id.map(|p| p.to_string()),
        created_at: now,
    })
}

pub fn replace_or_append_trailing_assistant_message(
    conn: &Connection,
    conversation_id: &str,
    content: &str,
    model: Option<&str>,
) -> Result<AiMessage, String> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err("Message content cannot be empty".into());
    }
    let messages = get_ai_messages(conn, conversation_id)?;
    if let Some(last) = messages.last() {
        if last.role == "assistant" {
            let now = now_iso();
            conn.execute(
                "UPDATE ai_messages SET content = ?2, model = ?3, created_at = ?4 WHERE id = ?1",
                params![last.id, trimmed, model, now],
            )
            .map_err(|e| format!("Failed to replace assistant message: {e}"))?;
            conn.execute(
                "UPDATE ai_conversations SET updated_at = ?1 WHERE id = ?2",
                params![now, conversation_id],
            )
            .map_err(|e| format!("Failed to update conversation timestamp: {e}"))?;
            return Ok(AiMessage {
                id: last.id.clone(),
                conversation_id: conversation_id.to_string(),
                role: "assistant".to_string(),
                content: trimmed.to_string(),
                model: model.map(|m| m.to_string()),
                parent_message_id: last.parent_message_id.clone(),
                created_at: now,
            });
        }
    }
    append_ai_message(conn, conversation_id, "assistant", trimmed, model)
}

pub fn delete_ai_conversation(conn: &Connection, id: &str) -> Result<(), String> {
    let _ = get_ai_conversation(conn, id)?;
    conn.execute("DELETE FROM ai_conversations WHERE id = ?1", params![id])
        .map_err(|e| format!("Failed to delete conversation: {e}"))?;
    Ok(())
}

pub fn rename_ai_conversation(
    conn: &Connection,
    id: &str,
    title: &str,
) -> Result<AiConversation, String> {
    let _ = get_ai_conversation(conn, id)?;
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err("Conversation title cannot be empty".into());
    }
    let now = now_iso();
    conn.execute(
        "UPDATE ai_conversations SET title = ?1, updated_at = ?2 WHERE id = ?3",
        params![trimmed, now, id],
    )
    .map_err(|e| format!("Failed to rename conversation: {e}"))?;
    get_ai_conversation(conn, id)
}

// ============================================================================
// AI PROPOSALS & APPROVAL CENTRE
// ============================================================================

pub fn create_ai_proposal(
    conn: &Connection,
    conversation_id: &str,
    tool_name: &str,
    arguments_json: &str,
    summary: &str,
) -> Result<AiProposal, String> {
    let _ = get_ai_conversation(conn, conversation_id)?;
    let id = new_id("prop");
    let now = now_iso();

    conn.execute(
        "INSERT INTO ai_proposals (id, conversation_id, tool_name, arguments_json, summary, status, error_message, created_at, resolved_at) VALUES (?1, ?2, ?3, ?4, ?5, 'pending', NULL, ?6, NULL)",
        params![id, conversation_id, tool_name, arguments_json, summary, now],
    )
    .map_err(|e| format!("Failed to create AI proposal: {e}"))?;

    get_ai_proposal(conn, &id)
}

pub fn get_ai_proposal(conn: &Connection, id: &str) -> Result<AiProposal, String> {
    conn.query_row(
        "SELECT id, conversation_id, tool_name, arguments_json, summary, status, error_message, created_at, resolved_at FROM ai_proposals WHERE id = ?1",
        params![id],
        |row| {
            Ok(AiProposal {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                tool_name: row.get(2)?,
                arguments_json: row.get(3)?,
                summary: row.get(4)?,
                status: row.get(5)?,
                error_message: row.get(6)?,
                created_at: row.get(7)?,
                resolved_at: row.get(8)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("Failed to query proposal: {e}"))?
    .ok_or_else(|| format!("Proposal '{id}' not found"))
}

pub fn list_ai_proposals(
    conn: &Connection,
    status_filter: Option<&str>,
) -> Result<Vec<AiProposal>, String> {
    let sql = if status_filter.is_some() {
        "SELECT id, conversation_id, tool_name, arguments_json, summary, status, error_message, created_at, resolved_at FROM ai_proposals WHERE status = ?1 ORDER BY created_at DESC"
    } else {
        "SELECT id, conversation_id, tool_name, arguments_json, summary, status, error_message, created_at, resolved_at FROM ai_proposals ORDER BY created_at DESC"
    };

    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| format!("Failed to prepare list_ai_proposals query: {e}"))?;

    let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<AiProposal> {
        Ok(AiProposal {
            id: row.get(0)?,
            conversation_id: row.get(1)?,
            tool_name: row.get(2)?,
            arguments_json: row.get(3)?,
            summary: row.get(4)?,
            status: row.get(5)?,
            error_message: row.get(6)?,
            created_at: row.get(7)?,
            resolved_at: row.get(8)?,
        })
    };

    let rows = match status_filter {
        Some(status) => stmt.query_map(params![status], map_row),
        None => stmt.query_map([], map_row),
    }
    .map_err(|e| format!("Failed to execute list_ai_proposals query: {e}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to read proposal rows: {e}"))
}

pub fn approve_ai_proposal(conn: &Connection, id: &str) -> Result<AiProposal, String> {
    let existing = get_ai_proposal(conn, id)?;
    if existing.status != "pending" {
        return Err(format!(
            "Proposal '{id}' is already '{}' and cannot be approved again",
            existing.status
        ));
    }

    let now = now_iso();
    match crate::ai::tools::execute_approved_proposal(conn, &existing) {
        Ok(()) => {
            conn.execute(
                "UPDATE ai_proposals SET status = 'executed', error_message = NULL, resolved_at = ?1 WHERE id = ?2 AND status = 'pending'",
                params![now, id],
            )
            .map_err(|e| format!("Failed to mark proposal executed: {e}"))?;
            let _ = record_activity(conn, "Approved", "ai_proposal", &existing.summary);
        }
        Err(err_msg) => {
            conn.execute(
                "UPDATE ai_proposals SET status = 'failed', error_message = ?1, resolved_at = ?2 WHERE id = ?3 AND status = 'pending'",
                params![err_msg, now, id],
            )
            .map_err(|e| format!("Failed to record proposal failure: {e}"))?;
        }
    }

    get_ai_proposal(conn, id)
}

pub fn reject_ai_proposal(conn: &Connection, id: &str) -> Result<AiProposal, String> {
    let existing = get_ai_proposal(conn, id)?;
    if existing.status != "pending" {
        return Err(format!(
            "Proposal '{id}' is already '{}' and cannot be rejected",
            existing.status
        ));
    }

    let now = now_iso();
    conn.execute(
        "UPDATE ai_proposals SET status = 'rejected', resolved_at = ?1 WHERE id = ?2 AND status = 'pending'",
        params![now, id],
    )
    .map_err(|e| format!("Failed to reject proposal: {e}"))?;
    let _ = record_activity(conn, "Rejected", "ai_proposal", &existing.summary);

    get_ai_proposal(conn, id)
}

// ============================================================================
// USER PROFILE & AI CONTEXT
// ============================================================================

pub fn get_user_profile(conn: &Connection) -> Result<UserProfile, String> {
    let row: Option<UserProfile> = conn
        .query_row(
            "SELECT id, preferred_name, work_context, goals_priorities, interests,
                    preferred_language, personal_preferences, additional_context, enabled, updated_at
             FROM user_profile WHERE id = 'default'",
            [],
            |r| {
                let enabled_int: i64 = r.get(8)?;
                Ok(UserProfile {
                    id: r.get(0)?,
                    preferred_name: r.get(1)?,
                    work_context: r.get(2)?,
                    goals_priorities: r.get(3)?,
                    interests: r.get(4)?,
                    preferred_language: r.get(5)?,
                    personal_preferences: r.get(6)?,
                    additional_context: r.get(7)?,
                    enabled: enabled_int != 0,
                    updated_at: r.get(9)?,
                })
            },
        )
        .optional()
        .map_err(|e| format!("Failed to load user profile: {e}"))?;

    Ok(row.unwrap_or_else(|| UserProfile {
        id: "default".to_string(),
        preferred_name: String::new(),
        work_context: String::new(),
        goals_priorities: String::new(),
        interests: String::new(),
        preferred_language: "Hinglish".to_string(),
        personal_preferences: String::new(),
        additional_context: String::new(),
        enabled: true,
        updated_at: now_iso(),
    }))
}

pub fn save_user_profile(
    conn: &Connection,
    input: SaveUserProfileInput,
) -> Result<UserProfile, String> {
    let now = now_iso();
    let preferred_name = input.preferred_name.trim().to_string();
    let work_context = input.work_context.trim().to_string();
    let goals_priorities = input.goals_priorities.trim().to_string();
    let interests = input.interests.trim().to_string();
    let preferred_language = if input.preferred_language.trim().is_empty() {
        "Hinglish".to_string()
    } else {
        input.preferred_language.trim().to_string()
    };
    let personal_preferences = input.personal_preferences.trim().to_string();
    let additional_context = input.additional_context.trim().to_string();
    let enabled_int: i64 = if input.enabled { 1 } else { 0 };

    conn.execute(
        "INSERT INTO user_profile (
            id, preferred_name, work_context, goals_priorities, interests,
            preferred_language, personal_preferences, additional_context, enabled, updated_at
         ) VALUES ('default', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(id) DO UPDATE SET
            preferred_name = excluded.preferred_name,
            work_context = excluded.work_context,
            goals_priorities = excluded.goals_priorities,
            interests = excluded.interests,
            preferred_language = excluded.preferred_language,
            personal_preferences = excluded.personal_preferences,
            additional_context = excluded.additional_context,
            enabled = excluded.enabled,
            updated_at = excluded.updated_at",
        params![
            preferred_name,
            work_context,
            goals_priorities,
            interests,
            preferred_language,
            personal_preferences,
            additional_context,
            enabled_int,
            now
        ],
    )
    .map_err(|e| format!("Failed to save user profile: {e}"))?;

    get_user_profile(conn)
}

pub fn clear_user_profile(conn: &Connection) -> Result<UserProfile, String> {
    conn.execute("DELETE FROM user_profile WHERE id = 'default'", [])
        .map_err(|e| format!("Failed to clear user profile: {e}"))?;
    get_user_profile(conn)
}

pub fn get_ai_operation_by_key(
    conn: &Connection,
    idempotency_key: &str,
) -> Result<Option<AiOperationRecord>, String> {
    conn.query_row(
        "SELECT id, idempotency_key, conversation_id, request_id, action_type, entity_type, entity_id, status, sync_status, summary, error_message, created_at, updated_at FROM ai_operations WHERE idempotency_key = ?1",
        params![idempotency_key],
        |row| {
            Ok(AiOperationRecord {
                id: row.get(0)?,
                idempotency_key: row.get(1)?,
                conversation_id: row.get(2)?,
                request_id: row.get(3)?,
                action_type: row.get(4)?,
                entity_type: row.get(5)?,
                entity_id: row.get(6)?,
                status: row.get(7)?,
                sync_status: row.get(8)?,
                summary: row.get(9)?,
                error_message: row.get(10)?,
                created_at: row.get(11)?,
                updated_at: row.get(12)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("Failed to query ai_operations: {e}"))
}

pub fn record_ai_operation(
    conn: &Connection,
    idempotency_key: &str,
    conversation_id: Option<&str>,
    request_id: Option<&str>,
    action_type: &str,
    entity_type: &str,
    entity_id: Option<&str>,
    status: &str,
    sync_status: &str,
    summary: &str,
    error_message: Option<&str>,
) -> Result<AiOperationRecord, String> {
    let id = new_id("op");
    let now = now_iso();
    conn.execute(
        "INSERT INTO ai_operations (id, idempotency_key, conversation_id, request_id, action_type, entity_type, entity_id, status, sync_status, summary, error_message, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)
         ON CONFLICT(idempotency_key) DO UPDATE SET
            status = excluded.status,
            sync_status = excluded.sync_status,
            entity_id = COALESCE(excluded.entity_id, ai_operations.entity_id),
            summary = excluded.summary,
            error_message = excluded.error_message,
            updated_at = excluded.updated_at",
        params![
            id,
            idempotency_key,
            conversation_id,
            request_id,
            action_type,
            entity_type,
            entity_id,
            status,
            sync_status,
            summary,
            error_message,
            now
        ],
    )
    .map_err(|e| format!("Failed to record ai_operation: {e}"))?;

    get_ai_operation_by_key(conn, idempotency_key)?
        .ok_or_else(|| "Recorded ai_operation could not be read back".to_string())
}

pub fn update_ai_operation_sync_status(
    conn: &Connection,
    entity_type: &str,
    entity_id: &str,
    sync_status: &str,
    error_message: Option<&str>,
) -> Result<(), String> {
    let now = now_iso();
    conn.execute(
        "UPDATE ai_operations SET sync_status = ?3, error_message = ?4, updated_at = ?5 WHERE entity_type = ?1 AND entity_id = ?2",
        params![entity_type, entity_id, sync_status, error_message, now],
    )
    .map_err(|e| format!("Failed to update ai_operation sync status: {e}"))?;
    Ok(())
}
