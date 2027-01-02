mod ai;
mod commands;
mod db;
pub mod finance;
pub mod finance_bills;
mod google;
pub mod local_files;
mod models;

use ai::AiState;
use db::DbState;
use google::GoogleAuthState;
use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }

            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Failed to resolve app data dir: {e}"))?;
            let db_path = app_data_dir.join("nexus.db");
            let conn = db::init_database(&db_path)?;
            app.manage(DbState(Mutex::new(conn)));
            app.manage(AiState::new());
            app.manage(GoogleAuthState::new(app_data_dir));

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_projects,
            commands::create_project,
            commands::update_project,
            commands::delete_project,
            commands::list_milestones,
            commands::create_milestone,
            commands::update_milestone,
            commands::delete_milestone,
            commands::reorder_milestones,
            commands::list_tasks,
            commands::create_task,
            commands::update_task,
            commands::delete_task,
            commands::list_events,
            commands::create_event,
            commands::update_event,
            commands::delete_event,
            commands::list_notes,
            commands::create_note,
            commands::update_note,
            commands::delete_note,
            commands::list_activity,
            commands::get_dashboard_overview,
            commands::list_provider_configs,
            commands::save_provider_api_key,
            commands::clear_provider_api_key,
            commands::get_all_available_models,
            commands::get_rate_limits,
            commands::get_ai_config,
            commands::save_gemini_api_key,
            commands::clear_gemini_api_key,
            commands::save_ai_models,
            commands::check_ai_health,
            commands::list_ai_conversations,
            commands::create_ai_conversation,
            commands::get_ai_messages,
            commands::delete_ai_conversation,
            commands::rename_ai_conversation,
            commands::pin_ai_conversation,
            commands::search_ai_conversations,
            commands::cancel_ai_request,
            commands::send_ai_message,
            commands::list_ai_proposals,
            commands::get_ai_proposal,
            commands::approve_ai_proposal,
            commands::reject_ai_proposal,
            commands::connect_google,
            commands::get_google_auth_status,
            commands::disconnect_google,
            commands::refresh_google_auth,
            commands::list_google_calendars,
            commands::select_google_calendar,
            commands::get_calendar_sync_status,
            commands::sync_google_calendar,
            commands::list_google_task_lists,
            commands::configure_task_sync,
            commands::get_task_sync_status,
            commands::sync_google_tasks,
            commands::list_sync_conflicts,
            commands::resolve_sync_conflict,
            commands::undo_soft_delete,
            commands::get_drive_status,
            commands::list_accessible_drive_folders,
            commands::select_drive_root_folder,
            commands::create_drive_root_folder,
            commands::list_drive_folder,
            commands::search_drive_files,
            commands::read_drive_file,
            commands::create_drive_subfolder,
            commands::upload_drive_file,
            commands::rename_drive_item,
            commands::move_drive_item,
            commands::copy_drive_item,
            commands::download_drive_file,
            commands::delete_drive_item,
            commands::get_user_profile,
            commands::save_user_profile,
            commands::clear_user_profile,
            commands::list_memories,
            commands::create_memory,
            commands::update_memory,
            commands::delete_memory,
            commands::clear_all_memories,
            commands::list_memory_entities,
            commands::get_memory_settings,
            commands::update_memory_settings,
            commands::import_memories_from_notes,
            commands::get_storage_stats,
            commands::export_nexus_json_dialog,
            commands::create_sqlite_backup_dialog,
            commands::validate_nexus_backup,
            commands::restore_nexus_backup,
            commands::clear_ai_chat_history,
            commands::reset_nexus_local_data,
            commands::pick_local_folder,
            commands::list_local_folders,
            commands::add_local_folder,
            commands::update_local_folder,
            commands::remove_local_folder,
            commands::list_local_file_audit_logs,
            commands::get_dashboard_briefing,
            commands::get_ai_usage_summary,
            commands::get_finance_overview,
            commands::list_finance_accounts,
            commands::create_finance_account,
            commands::update_finance_account,
            commands::delete_finance_account,
            commands::list_finance_transactions,
            commands::create_finance_transaction,
            commands::update_finance_transaction,
            commands::delete_finance_transaction,
            commands::list_finance_loans,
            commands::create_finance_loan,
            commands::record_finance_loan_repayment,
            commands::delete_finance_loan,
            commands::upsert_finance_budget,
            commands::delete_finance_budget,
            commands::get_bills_dashboard,
            commands::create_recurring_rule,
            commands::update_recurring_rule,
            commands::delete_recurring_rule,
            commands::delete_bill_occurrence,
            commands::mark_bill_paid,
            commands::undo_bill_payment,
            commands::refresh_fx_rate,
            commands::update_fx_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
