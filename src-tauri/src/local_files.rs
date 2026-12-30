use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;

#[cfg(target_os = "windows")]
use std::os::windows::fs::MetadataExt;

pub const MAX_READ_FILE_BYTES: u64 = 5 * 1024 * 1024; // 5 MB
pub const MAX_WRITE_FILE_BYTES: usize = 2 * 1024 * 1024; // 2 MB
pub const MAX_CONTENT_CHARS: usize = 20_000;
pub const MAX_LIST_ENTRIES: usize = 200;
pub const MAX_SEARCH_RESULTS: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAllowedFolder {
    pub id: String,
    pub label: String,
    pub path: String,
    pub enabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileAuditEntry {
    pub id: String,
    pub operation: String,
    pub target_path: String,
    pub status: String,
    pub details: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_at: Option<String>,
    pub extension: Option<String>,
    pub root_label: String,
}

#[cfg(target_os = "windows")]
pub fn native_pick_folder_dialog() -> Result<Option<String>, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.FolderBrowserDialog
$dlg.Description = 'Select a folder to grant NEXUS Local PC Access'
$dlg.ShowNewFolderButton = $true
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
    Write-Output $dlg.SelectedPath
}
"#;
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-STA", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to open Windows folder picker: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Folder picker error: {}", stderr.trim()));
    }
    let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if chosen.is_empty() {
        Ok(None)
    } else {
        Ok(Some(chosen))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn native_pick_folder_dialog() -> Result<Option<String>, String> {
    Err("Native Windows folder picker is only supported on Windows.".to_string())
}

// ---------------------------------------------------------------------------
// Path Security & Authorization
// ---------------------------------------------------------------------------

fn is_reparse_or_symlink(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    false
}

fn has_parent_dir_component(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c, Component::ParentDir))
}

pub fn is_sensitive_or_system_path(path: &Path) -> bool {
    let lower_full = path.to_string_lossy().to_lowercase();

    // Never allow critical OS/system directories or sensitive app internals
    let blocked_dir_fragments = [
        "\\windows\\",
        "\\windows",
        "\\program files\\",
        "\\program files (x86)\\",
        "\\system32\\",
        "\\syswow64\\",
        "\\.git\\",
        "\\.ssh\\",
        "\\.gnupg\\",
        "\\appdata\\local\\google\\",
    ];
    for frag in blocked_dir_fragments {
        if lower_full.contains(frag) {
            return true;
        }
    }

    if let Some(file_name) = path.file_name().and_then(|n| n.to_str()) {
        let lower_name = file_name.to_lowercase();
        let blocked_names = [
            ".env",
            "api.json",
            "google_oauth_client.json",
            "credentials.json",
            "client_secret.json",
            "token.json",
            "nexus.db",
            "nexus.db-wal",
            "nexus.db-shm",
            "id_rsa",
            "id_ed25519",
            "authorized_keys",
            "known_hosts",
        ];
        if blocked_names.contains(&lower_name.as_str()) || lower_name.starts_with(".env.") {
            return true;
        }
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            let lower_ext = ext.to_lowercase();
            if ["pem", "key", "pfx", "p12", "kdbx"].contains(&lower_ext.as_str()) {
                return true;
            }
        }
    }

    false
}

fn verify_no_symlink_components_between(root: &Path, target: &Path) -> Result<(), String> {
    if is_reparse_or_symlink(root) {
        return Err("Approved folder root cannot be a symlink or junction.".to_string());
    }
    let rel = target
        .strip_prefix(root)
        .map_err(|_| "Path escapes approved folder boundary.".to_string())?;
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        if cur.exists() && is_reparse_or_symlink(&cur) {
            return Err(format!(
                "Access blocked: '{}' is a symlink or directory junction.",
                cur.display()
            ));
        }
    }
    Ok(())
}

fn canonicalize_root(root_str: &str) -> Result<PathBuf, String> {
    let p = Path::new(root_str);
    if !p.exists() || !p.is_dir() {
        return Err(format!("Approved folder '{}' does not exist.", root_str));
    }
    if is_reparse_or_symlink(p) {
        return Err(format!(
            "Approved folder '{}' is a symlink or junction, which is not permitted.",
            root_str
        ));
    }
    fs::canonicalize(p).map_err(|e| format!("Failed to resolve folder '{}': {}", root_str, e))
}

fn resolve_candidate_against_roots(
    raw_path: &str,
    roots: &[LocalAllowedFolder],
) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("File path cannot be empty.".to_string());
    }
    let raw = PathBuf::from(trimmed);
    if has_parent_dir_component(&raw) {
        return Err("Path traversal ('..') is not allowed.".to_string());
    }
    if raw.is_absolute() {
        return Ok(raw);
    }
    // If relative and there is exactly one enabled root, resolve inside it;
    // otherwise require an explicit path or unambiguous match.
    let enabled: Vec<&LocalAllowedFolder> = roots.iter().filter(|r| r.enabled).collect();
    if enabled.is_empty() {
        return Err("No approved Local PC folders are enabled in Settings.".to_string());
    }
    if enabled.len() == 1 {
        return Ok(PathBuf::from(&enabled[0].path).join(&raw));
    }
    // Check if relative path matches an existing file in exactly one root
    let mut matches = Vec::new();
    for r in &enabled {
        let cand = PathBuf::from(&r.path).join(&raw);
        if cand.exists() {
            matches.push(cand);
        }
    }
    if matches.len() == 1 {
        return Ok(matches.remove(0));
    }
    Err(format!(
        "Relative path '{}' is ambiguous across {} approved folders. Please specify the full path.",
        trimmed,
        enabled.len()
    ))
}

/// Authorize an EXISTING file or directory strictly inside an enabled approved folder.
pub fn authorize_existing_path(
    conn: &Connection,
    raw_path: &str,
) -> Result<(PathBuf, LocalAllowedFolder), String> {
    let roots = list_allowed_folders(conn)?;
    let enabled_roots: Vec<LocalAllowedFolder> =
        roots.into_iter().filter(|r| r.enabled).collect();
    if enabled_roots.is_empty() {
        return Err(
            "No Local PC folders are approved and enabled. Add one in Settings → Local PC Access."
                .to_string(),
        );
    }

    let candidate = resolve_candidate_against_roots(raw_path, &enabled_roots)?;
    if is_sensitive_or_system_path(&candidate) {
        return Err(
            "Access denied: credentials, secrets, database files, and system paths are blocked."
                .to_string(),
        );
    }
    if !candidate.exists() {
        return Err(format!("Path does not exist: '{}'.", candidate.display()));
    }
    if is_reparse_or_symlink(&candidate) {
        return Err("Access blocked: target is a symlink or directory junction.".to_string());
    }

    let canonical_target = fs::canonicalize(&candidate)
        .map_err(|e| format!("Failed to resolve path '{}': {}", candidate.display(), e))?;
    if is_sensitive_or_system_path(&canonical_target) {
        return Err(
            "Access denied: resolved path points to a protected or secret file.".to_string(),
        );
    }

    for root in enabled_roots {
        let Ok(canonical_root) = canonicalize_root(&root.path) else {
            continue;
        };
        if canonical_target.starts_with(&canonical_root) {
            verify_no_symlink_components_between(&canonical_root, &canonical_target)?;
            return Ok((canonical_target, root));
        }
    }

    Err(format!(
        "Access denied: '{}' is outside all enabled Local PC Access folders.",
        raw_path
    ))
}

/// Authorize a TARGET path that may not exist yet (for create_file / rename_file / move_file).
pub fn authorize_target_path(
    conn: &Connection,
    raw_path: &str,
) -> Result<(PathBuf, LocalAllowedFolder), String> {
    let roots = list_allowed_folders(conn)?;
    let enabled_roots: Vec<LocalAllowedFolder> =
        roots.into_iter().filter(|r| r.enabled).collect();
    if enabled_roots.is_empty() {
        return Err(
            "No Local PC folders are approved and enabled. Add one in Settings → Local PC Access."
                .to_string(),
        );
    }

    let candidate = resolve_candidate_against_roots(raw_path, &enabled_roots)?;
    if is_sensitive_or_system_path(&candidate) {
        return Err(
            "Access denied: credentials, secrets, database files, and system paths are blocked."
                .to_string(),
        );
    }
    if candidate.exists() && is_reparse_or_symlink(&candidate) {
        return Err("Access blocked: target is a symlink or directory junction.".to_string());
    }

    // Walk up until we find an existing ancestor directory to canonicalize
    let mut missing_tail: Vec<std::ffi::OsString> = Vec::new();
    let mut probe = candidate.clone();
    while !probe.exists() {
        let Some(name) = probe.file_name() else {
            return Err(format!("Invalid target path '{}'.", raw_path));
        };
        missing_tail.push(name.to_os_string());
        let Some(parent) = probe.parent() else {
            return Err(format!("Invalid target path '{}'.", raw_path));
        };
        probe = parent.to_path_buf();
    }

    if is_reparse_or_symlink(&probe) {
        return Err("Access blocked: parent directory is a symlink or junction.".to_string());
    }
    let mut canonical_target = fs::canonicalize(&probe)
        .map_err(|e| format!("Failed to resolve parent '{}': {}", probe.display(), e))?;
    for part in missing_tail.into_iter().rev() {
        canonical_target.push(part);
    }

    if is_sensitive_or_system_path(&canonical_target) {
        return Err(
            "Access denied: target path resolves to a protected or secret location.".to_string(),
        );
    }

    for root in enabled_roots {
        let Ok(canonical_root) = canonicalize_root(&root.path) else {
            continue;
        };
        if canonical_target.starts_with(&canonical_root) {
            verify_no_symlink_components_between(&canonical_root, &canonical_target)?;
            return Ok((canonical_target, root));
        }
    }

    Err(format!(
        "Access denied: '{}' is outside all enabled Local PC Access folders.",
        raw_path
    ))
}

// ---------------------------------------------------------------------------
// SQLite Folder Permissions & Audit Log
// ---------------------------------------------------------------------------

pub fn list_allowed_folders(conn: &Connection) -> Result<Vec<LocalAllowedFolder>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, label, path, enabled, created_at, updated_at
             FROM local_allowed_folders
             ORDER BY created_at ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(LocalAllowedFolder {
                id: row.get(0)?,
                label: row.get(1)?,
                path: row.get(2)?,
                enabled: row.get::<_, i64>(3)? != 0,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn add_allowed_folder(
    conn: &Connection,
    path: &str,
    label: Option<&str>,
) -> Result<LocalAllowedFolder, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Folder path cannot be empty.".to_string());
    }
    let raw = Path::new(trimmed);
    if has_parent_dir_component(raw) {
        return Err("Invalid folder path.".to_string());
    }
    if is_sensitive_or_system_path(raw) {
        return Err("System or sensitive directories cannot be added.".to_string());
    }
    let canonical = canonicalize_root(trimmed)?;
    if is_sensitive_or_system_path(&canonical) {
        return Err("System or sensitive directories cannot be added.".to_string());
    }

    let canonical_str = strip_windows_verbatim_prefix(&canonical);

    // Prevent duplicates
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM local_allowed_folders WHERE lower(path) = lower(?1) LIMIT 1",
            params![canonical_str],
            |row| row.get(0),
        )
        .ok();
    if existing.is_some() {
        return Err(format!("Folder '{}' is already added.", canonical_str));
    }

    let default_label = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Local Folder")
        .to_string();
    let final_label = label
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(default_label);

    let now = Utc::now().to_rfc3339();
    let folder = LocalAllowedFolder {
        id: Uuid::new_v4().to_string(),
        label: final_label,
        path: canonical_str,
        enabled: true,
        created_at: now.clone(),
        updated_at: now,
    };

    conn.execute(
        "INSERT INTO local_allowed_folders (id, label, path, enabled, created_at, updated_at)
         VALUES (?1, ?2, ?3, 1, ?4, ?5)",
        params![
            folder.id,
            folder.label,
            folder.path,
            folder.created_at,
            folder.updated_at
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(folder)
}

pub fn update_allowed_folder(
    conn: &Connection,
    id: &str,
    label: Option<&str>,
    enabled: Option<bool>,
) -> Result<LocalAllowedFolder, String> {
    let existing = conn
        .query_row(
            "SELECT id, label, path, enabled, created_at, updated_at
             FROM local_allowed_folders WHERE id = ?1",
            params![id],
            |row| {
                Ok(LocalAllowedFolder {
                    id: row.get(0)?,
                    label: row.get(1)?,
                    path: row.get(2)?,
                    enabled: row.get::<_, i64>(3)? != 0,
                    created_at: row.get(4)?,
                    updated_at: row.get(5)?,
                })
            },
        )
        .map_err(|_| "Approved folder not found.".to_string())?;

    let next_label = match label {
        Some(l) => {
            let t = l.trim();
            if t.is_empty() {
                return Err("Folder label cannot be empty.".to_string());
            }
            t.to_string()
        }
        None => existing.label,
    };
    let next_enabled = enabled.unwrap_or(existing.enabled);
    let now = Utc::now().to_rfc3339();

    conn.execute(
        "UPDATE local_allowed_folders
         SET label = ?1, enabled = ?2, updated_at = ?3
         WHERE id = ?4",
        params![next_label, if next_enabled { 1 } else { 0 }, now, id],
    )
    .map_err(|e| e.to_string())?;

    Ok(LocalAllowedFolder {
        id: existing.id,
        label: next_label,
        path: existing.path,
        enabled: next_enabled,
        created_at: existing.created_at,
        updated_at: now,
    })
}

pub fn remove_allowed_folder(conn: &Connection, id: &str) -> Result<(), String> {
    let changed = conn
        .execute("DELETE FROM local_allowed_folders WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err("Approved folder not found.".to_string());
    }
    Ok(())
}

pub fn record_file_audit(
    conn: &Connection,
    operation: &str,
    target_path: &str,
    status: &str,
    details: Option<&str>,
) {
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let _ = conn.execute(
        "INSERT INTO file_audit_logs (id, operation, target_path, status, details, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, operation, target_path, status, details, now],
    );
    let act_id = Uuid::new_v4().to_string();
    let _ = conn.execute(
        "INSERT INTO activity_log (id, action, entity_type, entity_title, created_at)
         VALUES (?1, ?2, 'local_file', ?3, ?4)",
        params![act_id, format!("{} ({})", operation, status), target_path, now],
    );
}

pub fn list_file_audit_logs(conn: &Connection, limit: usize) -> Result<Vec<FileAuditEntry>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, operation, target_path, status, details, created_at
             FROM file_audit_logs
             ORDER BY created_at DESC
             LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit as i64], |row| {
            Ok(FileAuditEntry {
                id: row.get(0)?,
                operation: row.get(1)?,
                target_path: row.get(2)?,
                status: row.get(3)?,
                details: row.get(4)?,
                created_at: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

fn strip_windows_verbatim_prefix(path: &Path) -> String {
    let s = path.to_string_lossy().to_string();
    s.strip_prefix("\\\\?\\").unwrap_or(&s).to_string()
}

fn format_system_time(st: std::time::SystemTime) -> String {
    let dt: chrono::DateTime<Utc> = st.into();
    dt.to_rfc3339()
}

// ---------------------------------------------------------------------------
// Read-Only AI Tools: list_files, search_files, read_file, get_file_metadata, summarize_file
// ---------------------------------------------------------------------------

pub fn tool_list_files(conn: &Connection, args: &Value) -> Result<Value, String> {
    let folder_arg = args.get("folder_path").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
    let recursive = args.get("recursive").and_then(|v| v.as_bool()).unwrap_or(false);
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .map(|n| (n as usize).clamp(1, MAX_LIST_ENTRIES))
        .unwrap_or(50);

    let mut entries: Vec<LocalFileEntry> = Vec::new();

    if let Some(folder_str) = folder_arg {
        let (canon, root) = authorize_existing_path(conn, folder_str)?;
        if !canon.is_dir() {
            return Err(format!("'{}' is not a directory.", folder_str));
        }
        let canon_root = canonicalize_root(&root.path)?;
        collect_dir_entries(&canon_root, &canon, &root.label, recursive, limit, &mut entries)?;
    } else {
        let roots: Vec<LocalAllowedFolder> = list_allowed_folders(conn)?
            .into_iter()
            .filter(|r| r.enabled)
            .collect();
        if roots.is_empty() {
            return Err(
                "No Local PC folders are approved and enabled. Ask the user to add one in Settings → Local PC Access."
                    .to_string(),
            );
        }
        for root in roots {
            if entries.len() >= limit {
                break;
            }
            if let Ok(canon_root) = canonicalize_root(&root.path) {
                let _ = collect_dir_entries(
                    &canon_root,
                    &canon_root,
                    &root.label,
                    recursive,
                    limit,
                    &mut entries,
                );
            }
        }
    }

    Ok(json!({
        "count": entries.len(),
        "files": entries
    }))
}

fn collect_dir_entries(
    canon_root: &Path,
    dir: &Path,
    root_label: &str,
    recursive: bool,
    limit: usize,
    out: &mut Vec<LocalFileEntry>,
) -> Result<(), String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("Failed to read directory: {}", e))?;
    for item in rd.flatten() {
        if out.len() >= limit {
            break;
        }
        let path = item.path();
        if is_reparse_or_symlink(&path) || is_sensitive_or_system_path(&path) {
            continue;
        }
        let Ok(canon) = fs::canonicalize(&path) else {
            continue;
        };
        if !canon.starts_with(canon_root) {
            continue;
        }
        let Ok(meta) = item.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        let name = item.file_name().to_string_lossy().to_string();
        let modified_at = meta.modified().ok().map(format_system_time);
        let extension = if is_dir {
            None
        } else {
            path.extension().and_then(|e| e.to_str()).map(|s| s.to_lowercase())
        };
        out.push(LocalFileEntry {
            name,
            path: strip_windows_verbatim_prefix(&canon),
            is_dir,
            size_bytes: if is_dir { 0 } else { meta.len() },
            modified_at,
            extension,
            root_label: root_label.to_string(),
        });
        if recursive && is_dir && out.len() < limit {
            let _ = collect_dir_entries(canon_root, &canon, root_label, true, limit, out);
        }
    }
    Ok(())
}

pub fn tool_search_files(conn: &Connection, args: &Value) -> Result<Value, String> {
    let query = args
        .get("query")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Missing required 'query' argument.".to_string())?;
    let folder_arg = args.get("folder_path").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
    let search_content = args.get("search_content").and_then(|v| v.as_bool()).unwrap_or(true);
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .map(|n| (n as usize).clamp(1, MAX_SEARCH_RESULTS))
        .unwrap_or(20);

    let q_lower = query.to_lowercase();
    let mut results: Vec<Value> = Vec::new();

    if let Some(folder_str) = folder_arg {
        let (canon, root) = authorize_existing_path(conn, folder_str)?;
        let canon_root = canonicalize_root(&root.path)?;
        search_dir_recursive(&canon_root, &canon, &root.label, &q_lower, search_content, limit, &mut results);
    } else {
        let roots: Vec<LocalAllowedFolder> = list_allowed_folders(conn)?
            .into_iter()
            .filter(|r| r.enabled)
            .collect();
        if roots.is_empty() {
            return Err(
                "No Local PC folders are approved and enabled. Add one in Settings → Local PC Access."
                    .to_string(),
            );
        }
        for root in roots {
            if results.len() >= limit {
                break;
            }
            if let Ok(canon_root) = canonicalize_root(&root.path) {
                search_dir_recursive(
                    &canon_root,
                    &canon_root,
                    &root.label,
                    &q_lower,
                    search_content,
                    limit,
                    &mut results,
                );
            }
        }
    }

    Ok(json!({
        "query": query,
        "count": results.len(),
        "matches": results
    }))
}

fn search_dir_recursive(
    canon_root: &Path,
    dir: &Path,
    root_label: &str,
    q_lower: &str,
    search_content: bool,
    limit: usize,
    out: &mut Vec<Value>,
) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for item in rd.flatten() {
        if out.len() >= limit {
            break;
        }
        let path = item.path();
        if is_reparse_or_symlink(&path) || is_sensitive_or_system_path(&path) {
            continue;
        }
        let Ok(canon) = fs::canonicalize(&path) else {
            continue;
        };
        if !canon.starts_with(canon_root) {
            continue;
        }
        let Ok(meta) = item.metadata() else {
            continue;
        };
        if meta.is_dir() {
            search_dir_recursive(canon_root, &canon, root_label, q_lower, search_content, limit, out);
            continue;
        }

        let name = item.file_name().to_string_lossy().to_string();
        let name_matches = name.to_lowercase().contains(q_lower);
        let mut snippet: Option<String> = None;

        if search_content && meta.len() <= MAX_READ_FILE_BYTES && is_plain_text_ext(&canon) {
            if let Ok(text) = fs::read_to_string(&canon) {
                if let Some(pos) = text.to_lowercase().find(q_lower) {
                    let start = text.floor_char_boundary(pos.saturating_sub(60));
                    let end = text.ceil_char_boundary((pos + q_lower.len() + 100).min(text.len()));
                    snippet = Some(text[start..end].trim().to_string());
                }
            }
        }

        if name_matches || snippet.is_some() {
            out.push(json!({
                "name": name,
                "path": strip_windows_verbatim_prefix(&canon),
                "rootLabel": root_label,
                "sizeBytes": meta.len(),
                "matchedBy": if name_matches && snippet.is_some() { "name_and_content" } else if name_matches { "name" } else { "content" },
                "snippet": snippet,
            }));
        }
    }
}

fn is_plain_text_ext(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_lowercase().as_str(),
        "txt" | "md" | "markdown" | "csv" | "tsv" | "json" | "log" | "yaml" | "yml" | "toml" | "xml" | "ini" | "cfg"
    )
}

fn extract_office_xml_text(path: &Path, ext: &str) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let entry_name = if ext == "docx" {
            "word/document.xml"
        } else if ext == "xlsx" {
            "xl/sharedStrings.xml"
        } else {
            return Err(format!("Unsupported office format '.{}'.", ext));
        };

        let path_str = strip_windows_verbatim_prefix(path);
        let script = format!(
            r#"
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead('{}')
try {{
    $entry = $zip.GetEntry('{}')
    if ($null -eq $entry) {{ exit 2 }}
    $reader = New-Object System.IO.StreamReader($entry.Open(), [System.Text.Encoding]::UTF8)
    $xml = $reader.ReadToEnd()
    $reader.Close()
    $plain = [System.Text.RegularExpressions.Regex]::Replace($xml, '<[^>]+>', ' ')
    $plain = [System.Net.WebUtility]::HtmlDecode($plain)
    $plain = [System.Text.RegularExpressions.Regex]::Replace($plain, '\s+', ' ').Trim()
    [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
    Write-Output $plain
}} finally {{
    $zip.Dispose()
}}
"#,
            path_str.replace('\'', "''"),
            entry_name
        );

        let output = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to read .{} file: {}", ext, e))?;

        if !output.status.success() {
            return Err(format!(
                "Could not extract text from .{} file (it may be empty or corrupted).",
                ext
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err(format!("Reading .{} files is only supported on Windows.", ext))
    }
}

fn read_supported_file_text(canon: &Path) -> Result<(String, bool), String> {
    let meta = fs::metadata(canon).map_err(|e| format!("Failed to inspect file: {}", e))?;
    if !meta.is_file() {
        return Err("Target path is a directory, not a file.".to_string());
    }
    if meta.len() > MAX_READ_FILE_BYTES {
        return Err(format!(
            "File exceeds the 5 MB safety limit ({} bytes).",
            meta.len()
        ));
    }

    let ext = canon
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    let raw_text = if is_plain_text_ext(canon) || ext.is_empty() {
        fs::read_to_string(canon).map_err(|_| {
            format!(
                "Unsupported or non-UTF8 file format '.{}'. Supported formats: TXT, MD, CSV, JSON, LOG, DOCX, XLSX.",
                ext
            )
        })?
    } else if ext == "docx" || ext == "xlsx" {
        extract_office_xml_text(canon, &ext)?
    } else {
        return Err(format!(
            "Unsupported file format '.{}'. Supported formats: TXT, MD, CSV, JSON, LOG, DOCX, XLSX.",
            ext
        ));
    };

    let mut truncated = false;
    let final_text = if raw_text.chars().count() > MAX_CONTENT_CHARS {
        truncated = true;
        raw_text.chars().take(MAX_CONTENT_CHARS).collect()
    } else {
        raw_text
    };

    Ok((final_text, truncated))
}

pub fn tool_read_file(conn: &Connection, args: &Value) -> Result<Value, String> {
    let path_str = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing required 'path' argument.".to_string())?;
    let (canon, root) = authorize_existing_path(conn, path_str)?;
    let (content, truncated) = read_supported_file_text(&canon)?;
    Ok(json!({
        "path": strip_windows_verbatim_prefix(&canon),
        "rootLabel": root.label,
        "truncated": truncated,
        "content": content
    }))
}

pub fn tool_get_file_metadata(conn: &Connection, args: &Value) -> Result<Value, String> {
    let path_str = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing required 'path' argument.".to_string())?;
    let (canon, root) = authorize_existing_path(conn, path_str)?;
    let meta = fs::metadata(&canon).map_err(|e| format!("Failed to read metadata: {}", e))?;
    Ok(json!({
        "name": canon.file_name().and_then(|n| n.to_str()).unwrap_or(""),
        "path": strip_windows_verbatim_prefix(&canon),
        "rootLabel": root.label,
        "isDir": meta.is_dir(),
        "sizeBytes": meta.len(),
        "readonly": meta.permissions().readonly(),
        "extension": canon.extension().and_then(|e| e.to_str()).map(|s| s.to_lowercase()),
        "modifiedAt": meta.modified().ok().map(format_system_time),
        "createdAt": meta.created().ok().map(format_system_time),
    }))
}

pub fn tool_summarize_file(conn: &Connection, args: &Value) -> Result<Value, String> {
    let path_str = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing required 'path' argument.".to_string())?;
    let (canon, root) = authorize_existing_path(conn, path_str)?;
    let meta = fs::metadata(&canon).map_err(|e| format!("Failed to inspect file: {}", e))?;
    let (content, truncated) = read_supported_file_text(&canon)?;
    let line_count = content.lines().count();
    let word_count = content.split_whitespace().count();
    Ok(json!({
        "path": strip_windows_verbatim_prefix(&canon),
        "rootLabel": root.label,
        "sizeBytes": meta.len(),
        "lineCount": line_count,
        "wordCount": word_count,
        "truncated": truncated,
        "excerpt": content
    }))
}

// ---------------------------------------------------------------------------
// Write Proposals (Approval-Gated Only) & Execution
// ---------------------------------------------------------------------------

pub fn validate_file_proposal(
    conn: &Connection,
    tool_name: &str,
    args: &Value,
) -> Result<(Value, String), String> {
    match tool_name {
        "propose_create_file" => {
            let path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing 'path' for propose_create_file.".to_string())?;
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing 'content' for propose_create_file.".to_string())?;
            if content.len() > MAX_WRITE_FILE_BYTES {
                return Err("File content exceeds 2 MB write limit.".to_string());
            }
            let overwrite = args.get("overwrite").and_then(|v| v.as_bool()).unwrap_or(false);
            let (canon, _) = authorize_target_path(conn, path)?;
            if canon.exists() && !overwrite {
                return Err(format!(
                    "File '{}' already exists. Set overwrite=true only if the user explicitly asked to overwrite it.",
                    strip_windows_verbatim_prefix(&canon)
                ));
            }
            let display_path = strip_windows_verbatim_prefix(&canon);
            let payload = json!({
                "path": display_path,
                "content": content,
                "overwrite": overwrite,
            });
            let preview_chars: String = content.chars().take(120).collect();
            let explanation = format!(
                "Create file '{}' ({} bytes){}",
                display_path,
                content.len(),
                if preview_chars.is_empty() {
                    String::new()
                } else {
                    format!(" — preview: \"{}\"", preview_chars.replace('\n', " "))
                }
            );
            Ok((payload, explanation))
        }
        "propose_edit_file" => {
            let path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing 'path' for propose_edit_file.".to_string())?;
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing 'content' for propose_edit_file.".to_string())?;
            if content.len() > MAX_WRITE_FILE_BYTES {
                return Err("File content exceeds 2 MB write limit.".to_string());
            }
            let mode = args
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("replace");
            if !["replace", "append"].contains(&mode) {
                return Err("mode must be 'replace' or 'append'.".to_string());
            }
            let (canon, _) = authorize_existing_path(conn, path)?;
            if !canon.is_file() {
                return Err("Target path must be an existing file.".to_string());
            }
            let display_path = strip_windows_verbatim_prefix(&canon);
            let payload = json!({
                "path": display_path,
                "content": content,
                "mode": mode,
            });
            let explanation = format!(
                "Edit file '{}' (mode: {}, {} bytes)",
                display_path,
                mode,
                content.len()
            );
            Ok((payload, explanation))
        }
        "propose_rename_file" => {
            let path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing 'path' for propose_rename_file.".to_string())?;
            let new_name = args
                .get("new_name")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Missing 'new_name' for propose_rename_file.".to_string())?;
            if new_name.contains('\\') || new_name.contains('/') || new_name.contains("..") {
                return Err("new_name must be a file name only, without directory separators.".to_string());
            }
            let (canon_src, _) = authorize_existing_path(conn, path)?;
            let parent = canon_src
                .parent()
                .ok_or_else(|| "Invalid source file parent.".to_string())?;
            let dest = parent.join(new_name);
            let (canon_dest, _) = authorize_target_path(conn, &dest.to_string_lossy())?;
            if canon_dest.exists() {
                return Err(format!(
                    "Destination '{}' already exists.",
                    strip_windows_verbatim_prefix(&canon_dest)
                ));
            }
            let src_display = strip_windows_verbatim_prefix(&canon_src);
            let dest_display = strip_windows_verbatim_prefix(&canon_dest);
            let payload = json!({
                "path": src_display,
                "new_name": new_name,
                "destination": dest_display,
            });
            let explanation = format!("Rename '{}' → '{}'", src_display, new_name);
            Ok((payload, explanation))
        }
        "propose_move_file" => {
            let source_path = args
                .get("source_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing 'source_path' for propose_move_file.".to_string())?;
            let destination_path = args
                .get("destination_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing 'destination_path' for propose_move_file.".to_string())?;
            let (canon_src, _) = authorize_existing_path(conn, source_path)?;
            let (canon_dest, _) = authorize_target_path(conn, destination_path)?;
            if canon_dest.exists() {
                return Err(format!(
                    "Destination '{}' already exists.",
                    strip_windows_verbatim_prefix(&canon_dest)
                ));
            }
            let src_display = strip_windows_verbatim_prefix(&canon_src);
            let dest_display = strip_windows_verbatim_prefix(&canon_dest);
            let payload = json!({
                "source_path": src_display,
                "destination_path": dest_display,
            });
            let explanation = format!("Move '{}' → '{}'", src_display, dest_display);
            Ok((payload, explanation))
        }
        "propose_delete_file" => {
            let path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing 'path' for propose_delete_file.".to_string())?;
            let (canon, _) = authorize_existing_path(conn, path)?;
            if !canon.is_file() {
                return Err("Only files can be proposed for deletion (not directories).".to_string());
            }
            let display_path = strip_windows_verbatim_prefix(&canon);
            let payload = json!({ "path": display_path });
            let explanation = format!("Delete local file '{}'", display_path);
            Ok((payload, explanation))
        }
        _ => Err(format!("Unsupported file proposal tool: {}", tool_name)),
    }
}

/// Revalidate permissions immediately before execution and execute the approved file action.
pub fn execute_file_proposal(
    conn: &Connection,
    tool_name: &str,
    payload: &Value,
) -> Result<(), String> {
    let result = match tool_name {
        "propose_create_file" => {
            let path = payload
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Invalid payload: missing path".to_string())?;
            let content = payload
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Invalid payload: missing content".to_string())?;
            let overwrite = payload
                .get("overwrite")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let (canon, _) = authorize_target_path(conn, path)?;
            if canon.exists() && !overwrite {
                return Err(format!(
                    "Refused to overwrite existing file '{}' without explicit approval.",
                    strip_windows_verbatim_prefix(&canon)
                ));
            }
            if let Some(parent) = canon.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create parent directory: {}", e))?;
            }
            fs::write(&canon, content.as_bytes())
                .map_err(|e| format!("Failed to write file: {}", e))?;
            record_file_audit(
                conn,
                "create_file",
                &strip_windows_verbatim_prefix(&canon),
                "executed",
                Some(&format!("{} bytes", content.len())),
            );
            Ok(())
        }
        "propose_edit_file" => {
            let path = payload
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Invalid payload: missing path".to_string())?;
            let content = payload
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Invalid payload: missing content".to_string())?;
            let mode = payload
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("replace");
            let (canon, _) = authorize_existing_path(conn, path)?;
            if mode == "append" {
                use std::io::Write;
                let mut f = fs::OpenOptions::new()
                    .append(true)
                    .open(&canon)
                    .map_err(|e| format!("Failed to open file for append: {}", e))?;
                f.write_all(content.as_bytes())
                    .map_err(|e| format!("Failed to append to file: {}", e))?;
            } else {
                fs::write(&canon, content.as_bytes())
                    .map_err(|e| format!("Failed to update file: {}", e))?;
            }
            record_file_audit(
                conn,
                "edit_file",
                &strip_windows_verbatim_prefix(&canon),
                "executed",
                Some(&format!("mode={}, {} bytes", mode, content.len())),
            );
            Ok(())
        }
        "propose_rename_file" => {
            let path = payload
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Invalid payload: missing path".to_string())?;
            let new_name = payload
                .get("new_name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Invalid payload: missing new_name".to_string())?;
            let (canon_src, _) = authorize_existing_path(conn, path)?;
            let dest = canon_src
                .parent()
                .ok_or_else(|| "Invalid parent".to_string())?
                .join(new_name);
            let (canon_dest, _) = authorize_target_path(conn, &dest.to_string_lossy())?;
            if canon_dest.exists() {
                return Err("Destination file already exists.".to_string());
            }
            fs::rename(&canon_src, &canon_dest)
                .map_err(|e| format!("Failed to rename file: {}", e))?;
            record_file_audit(
                conn,
                "rename_file",
                &strip_windows_verbatim_prefix(&canon_dest),
                "executed",
                Some(&format!("from {}", strip_windows_verbatim_prefix(&canon_src))),
            );
            Ok(())
        }
        "propose_move_file" => {
            let source_path = payload
                .get("source_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Invalid payload: missing source_path".to_string())?;
            let destination_path = payload
                .get("destination_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Invalid payload: missing destination_path".to_string())?;
            let (canon_src, _) = authorize_existing_path(conn, source_path)?;
            let (canon_dest, _) = authorize_target_path(conn, destination_path)?;
            if canon_dest.exists() {
                return Err("Destination file already exists.".to_string());
            }
            if let Some(parent) = canon_dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create destination folder: {}", e))?;
            }
            fs::rename(&canon_src, &canon_dest)
                .map_err(|e| format!("Failed to move file: {}", e))?;
            record_file_audit(
                conn,
                "move_file",
                &strip_windows_verbatim_prefix(&canon_dest),
                "executed",
                Some(&format!("from {}", strip_windows_verbatim_prefix(&canon_src))),
            );
            Ok(())
        }
        "propose_delete_file" => {
            let path = payload
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Invalid payload: missing path".to_string())?;
            let (canon, _) = authorize_existing_path(conn, path)?;
            if !canon.is_file() {
                return Err("Only files can be deleted.".to_string());
            }
            fs::remove_file(&canon).map_err(|e| format!("Failed to delete file: {}", e))?;
            record_file_audit(
                conn,
                "delete_file",
                &strip_windows_verbatim_prefix(&canon),
                "executed",
                None,
            );
            Ok(())
        }
        _ => Err(format!("Unsupported file proposal: {}", tool_name)),
    };

    if let Err(ref err) = result {
        let target = payload
            .get("path")
            .or_else(|| payload.get("destination_path"))
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        record_file_audit(conn, tool_name, target, "failed", Some(err));
    }
    result
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn temp_test_dir(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("nexus_local_files_{}_{}", name, Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap();
        base
    }

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        db::run_migrations(&conn).unwrap();
        conn
    }

    #[test]
    fn folder_permissions_persist_toggle_and_remove() {
        let dir = temp_test_dir("perms");
        let conn = setup_db();

        let added = add_allowed_folder(&conn, dir.to_str().unwrap(), Some("Work Docs")).unwrap();
        assert_eq!(added.label, "Work Docs");
        assert!(added.enabled);

        let list = list_allowed_folders(&conn).unwrap();
        assert_eq!(list.len(), 1);

        let updated = update_allowed_folder(&conn, &added.id, Some("Projects"), Some(false)).unwrap();
        assert_eq!(updated.label, "Projects");
        assert!(!updated.enabled);

        remove_allowed_folder(&conn, &added.id).unwrap();
        assert!(list_allowed_folders(&conn).unwrap().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn blocks_unauthorized_paths_traversal_and_secrets() {
        let allowed = temp_test_dir("allowed");
        let outside = temp_test_dir("outside");
        let secret_file = allowed.join(".env");
        let outside_file = outside.join("secret.txt");
        fs::write(&secret_file, "API_KEY=123").unwrap();
        fs::write(&outside_file, "outside").unwrap();

        let conn = setup_db();
        add_allowed_folder(&conn, allowed.to_str().unwrap(), Some("Allowed")).unwrap();

        // Outside root rejected
        assert!(authorize_existing_path(&conn, outside_file.to_str().unwrap()).is_err());

        // Path traversal rejected
        let traversal = format!("{}\\..\\outside\\secret.txt", allowed.display());
        assert!(authorize_existing_path(&conn, &traversal).is_err());

        // Secret file inside allowed root rejected
        assert!(authorize_existing_path(&conn, secret_file.to_str().unwrap()).is_err());

        let _ = fs::remove_dir_all(&allowed);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn read_search_and_summarize_work_only_when_enabled() {
        let dir = temp_test_dir("read_search");
        let note = dir.join("project_proposal.md");
        fs::write(&note, "# NEXUS Proposal\nDeadline is Friday.\nBudget approved.").unwrap();

        let conn = setup_db();
        let folder = add_allowed_folder(&conn, dir.to_str().unwrap(), Some("Docs")).unwrap();

        let listed = tool_list_files(&conn, &json!({ "recursive": true })).unwrap();
        assert_eq!(listed["count"], 1);

        let searched = tool_search_files(&conn, &json!({ "query": "proposal" })).unwrap();
        assert_eq!(searched["count"], 1);

        let read = tool_read_file(&conn, &json!({ "path": note.to_str().unwrap() })).unwrap();
        assert!(read["content"].as_str().unwrap().contains("Budget approved"));

        let summary = tool_summarize_file(&conn, &json!({ "path": note.to_str().unwrap() })).unwrap();
        assert_eq!(summary["lineCount"], 3);

        // Disable folder -> access must be blocked
        update_allowed_folder(&conn, &folder.id, None, Some(false)).unwrap();
        assert!(tool_read_file(&conn, &json!({ "path": note.to_str().unwrap() })).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_size_limit_enforced() {
        let dir = temp_test_dir("sizelimit");
        let big = dir.join("huge.txt");
        let data = vec![b'a'; (MAX_READ_FILE_BYTES as usize) + 128];
        fs::write(&big, data).unwrap();

        let conn = setup_db();
        add_allowed_folder(&conn, dir.to_str().unwrap(), Some("Big")).unwrap();

        let err = tool_read_file(&conn, &json!({ "path": big.to_str().unwrap() })).unwrap_err();
        assert!(err.contains("5 MB"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_requires_approval_revalidates_permissions_and_audits() {
        let dir = temp_test_dir("writes");
        let target = dir.join("meeting_notes.txt");

        let conn = setup_db();
        let folder = add_allowed_folder(&conn, dir.to_str().unwrap(), Some("Notes")).unwrap();

        let (payload, explanation) = validate_file_proposal(
            &conn,
            "propose_create_file",
            &json!({
                "path": target.to_str().unwrap(),
                "content": "Action items: ship 3E-5"
            }),
        )
        .unwrap();
        assert!(explanation.contains("meeting_notes.txt"));
        // File must NOT exist before approval
        assert!(!target.exists());

        // Revoking folder before approval must block execution
        update_allowed_folder(&conn, &folder.id, None, Some(false)).unwrap();
        assert!(execute_file_proposal(&conn, "propose_create_file", &payload).is_err());
        assert!(!target.exists());

        // Re-enable -> approve executes and writes audit log
        update_allowed_folder(&conn, &folder.id, None, Some(true)).unwrap();
        execute_file_proposal(&conn, "propose_create_file", &payload).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "Action items: ship 3E-5");

        // Duplicate create without overwrite=true must fail
        assert!(validate_file_proposal(
            &conn,
            "propose_create_file",
            &json!({
                "path": target.to_str().unwrap(),
                "content": "overwrite attempt"
            })
        )
        .is_err());

        // Edit, rename, delete lifecycle
        let (edit_payload, _) = validate_file_proposal(
            &conn,
            "propose_edit_file",
            &json!({
                "path": target.to_str().unwrap(),
                "content": "\nAdded line",
                "mode": "append"
            }),
        )
        .unwrap();
        execute_file_proposal(&conn, "propose_edit_file", &edit_payload).unwrap();
        assert!(fs::read_to_string(&target).unwrap().contains("Added line"));

        let (del_payload, _) = validate_file_proposal(
            &conn,
            "propose_delete_file",
            &json!({ "path": target.to_str().unwrap() }),
        )
        .unwrap();
        execute_file_proposal(&conn, "propose_delete_file", &del_payload).unwrap();
        assert!(!target.exists());

        let logs = list_file_audit_logs(&conn, 10).unwrap();
        assert!(logs.iter().any(|l| l.operation == "create_file" && l.status == "executed"));
        assert!(logs.iter().any(|l| l.operation == "delete_file" && l.status == "executed"));

        let _ = fs::remove_dir_all(&dir);
    }
}
