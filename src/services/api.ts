import { invoke } from '@tauri-apps/api/core';
import type {
  ActivityLogEntry,
  AiConversation,
  AiMessage,
  AiProposal,
  AiUsageSummary,
  CalendarEvent,
  CalendarSyncStatus,
  CalendarSyncSummary,
  DriveDownloadedFile,
  DriveItem,
  DriveStatus,
  FileAuditEntry,
  CreateEventInput,
  CreateMemoryInput,
  CreateMilestoneInput,
  CreateNoteInput,
  CreateProjectInput,
  CreateTaskInput,
  DashboardBriefing,
  DashboardOverview,
  GoogleAuthStatus,
  GoogleCalendarInfo,
  GoogleTaskListInfo,
  ImportMemoriesResult,
  LocalAllowedFolder,
  MemoryEntity,
  MemoryRecord,
  MemorySettings,
  NexusBackupPreview,
  Note,
  AiConfig,
  AiHealth,
  AvailableModelOption,
  BillOccurrence,
  BillsDashboard,
  ExchangeRateInfo,
  FinanceAccount,
  FinanceBudget,
  FinanceLoan,
  FinanceOverview,
  FinanceTransaction,
  FxSettings,
  ProviderConfigInfo,
  ProviderRateLimit,
  RecurringExpenseRule,
  Project,
  ProjectMilestone,
  RestoreSummary,
  SaveUserProfileInput,
  SendAiMessageResult,
  StorageStats,
  SyncConflictItem,
  Task,
  TaskSyncStatus,
  TaskSyncSummary,
  UpdateEventInput,
  UpdateMemoryInput,
  UpdateMilestoneInput,
  UpdateNoteInput,
  UpdateProjectInput,
  UpdateTaskInput,
  UserProfile,
} from '../types/models';

export function isTauriRuntime(): boolean {
  return (
    typeof window !== 'undefined' &&
    '__TAURI_INTERNALS__' in window
  );
}

export function getErrorMessage(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  return 'An unexpected database error occurred.';
}

async function callCommand<T>(
  command: string,
  args?: Record<string, unknown>
): Promise<T> {
  if (!isTauriRuntime()) {
    throw new Error(
      `Tauri runtime unavailable for "${command}". Launch via NEXUS desktop app.`
    );
  }
  return invoke<T>(command, args);
}

export const nexusApi = {
  // Dashboard
  getDashboardOverview: () =>
    callCommand<DashboardOverview>('get_dashboard_overview'),
  listActivity: (limit = 20) =>
    callCommand<ActivityLogEntry[]>('list_activity', { limit }),

  // Projects
  listProjects: () => callCommand<Project[]>('list_projects'),
  createProject: (input: CreateProjectInput) =>
    callCommand<Project>('create_project', { input }),
  updateProject: (input: UpdateProjectInput) =>
    callCommand<Project>('update_project', { input }),
  deleteProject: (id: string) =>
    callCommand<void>('delete_project', { id }),

  // Project Milestones
  listMilestones: (projectId?: string) =>
    callCommand<ProjectMilestone[]>('list_milestones', {
      projectId: projectId ?? null,
    }),
  createMilestone: (input: CreateMilestoneInput) =>
    callCommand<ProjectMilestone>('create_milestone', { input }),
  updateMilestone: (input: UpdateMilestoneInput) =>
    callCommand<ProjectMilestone>('update_milestone', { input }),
  deleteMilestone: (id: string) =>
    callCommand<void>('delete_milestone', { id }),
  reorderMilestones: (projectId: string, orderedIds: string[]) =>
    callCommand<ProjectMilestone[]>('reorder_milestones', {
      projectId,
      orderedIds,
    }),

  // Tasks
  listTasks: () => callCommand<Task[]>('list_tasks'),
  createTask: (input: CreateTaskInput) =>
    callCommand<Task>('create_task', { input }),
  updateTask: (input: UpdateTaskInput) =>
    callCommand<Task>('update_task', { input }),
  deleteTask: (id: string) => callCommand<void>('delete_task', { id }),

  // Calendar Events
  listEvents: () => callCommand<CalendarEvent[]>('list_events'),
  createEvent: (input: CreateEventInput) =>
    callCommand<CalendarEvent>('create_event', { input }),
  updateEvent: (input: UpdateEventInput) =>
    callCommand<CalendarEvent>('update_event', { input }),
  deleteEvent: (id: string) => callCommand<void>('delete_event', { id }),

  // Notes
  listNotes: () => callCommand<Note[]>('list_notes'),
  createNote: (input: CreateNoteInput) =>
    callCommand<Note>('create_note', { input }),
  updateNote: (input: UpdateNoteInput) =>
    callCommand<Note>('update_note', { input }),
  deleteNote: (id: string) => callCommand<void>('delete_note', { id }),

  // Multi-Provider AI (Gemini, Groq, OpenAI, OpenRouter)
  listProviderConfigs: () =>
    callCommand<ProviderConfigInfo[]>('list_provider_configs'),
  saveProviderApiKey: (provider: string, apiKey: string) =>
    callCommand<string[]>('save_provider_api_key', { provider, apiKey }),
  clearProviderApiKey: (provider: string) =>
    callCommand<void>('clear_provider_api_key', { provider }),
  getAllAvailableModels: () =>
    callCommand<AvailableModelOption[]>('get_all_available_models'),
  getRateLimits: () =>
    callCommand<ProviderRateLimit[]>('get_rate_limits'),

  // Finance & Personal CFO
  getFinanceOverview: () =>
    callCommand<FinanceOverview>('get_finance_overview'),
  listFinanceAccounts: () =>
    callCommand<FinanceAccount[]>('list_finance_accounts'),
  createFinanceAccount: (input: {
    name: string;
    accountType?: string;
    currency?: string;
    balance?: number;
    entity?: string;
    notes?: string;
  }) => callCommand<FinanceAccount>('create_finance_account', { input }),
  deleteFinanceAccount: (id: string) =>
    callCommand<void>('delete_finance_account', { id }),
  listFinanceTransactions: (limit?: number, currency?: string, entity?: string) =>
    callCommand<FinanceTransaction[]>('list_finance_transactions', {
      limit: limit ?? null,
      currency: currency ?? null,
      entity: entity ?? null,
    }),
  createFinanceTransaction: (input: {
    accountId?: string | null;
    txType: string;
    amount: number;
    currency?: string;
    category?: string;
    description: string;
    entity?: string;
    txDate?: string;
    status?: string;
    isRecurring?: boolean;
    recurringInterval?: string;
  }) => callCommand<FinanceTransaction>('create_finance_transaction', { input }),
  deleteFinanceTransaction: (id: string) =>
    callCommand<void>('delete_finance_transaction', { id }),
  listFinanceLoans: () =>
    callCommand<FinanceLoan[]>('list_finance_loans'),
  createFinanceLoan: (input: {
    direction: string;
    counterparty: string;
    principalAmount: number;
    remainingAmount?: number;
    currency?: string;
    dueDate?: string;
    entity?: string;
    notes?: string;
  }) => callCommand<FinanceLoan>('create_finance_loan', { input }),
  recordFinanceLoanRepayment: (input: {
    loanId: string;
    amount: number;
    accountId?: string | null;
    txDate?: string;
    notes?: string;
  }) => callCommand<FinanceLoan>('record_finance_loan_repayment', { input }),
  deleteFinanceLoan: (id: string) =>
    callCommand<void>('delete_finance_loan', { id }),
  upsertFinanceBudget: (input: {
    category: string;
    currency?: string;
    monthlyLimit: number;
    entity?: string;
  }) => callCommand<FinanceBudget>('upsert_finance_budget', { input }),
  deleteFinanceBudget: (id: string) =>
    callCommand<void>('delete_finance_budget', { id }),

  // Bills, Recurring Expenses & Live FX Rate
  getBillsDashboard: () =>
    callCommand<BillsDashboard>('get_bills_dashboard'),
  createRecurringRule: (input: {
    name: string;
    amount: number;
    currency?: string;
    category?: string;
    entity?: string;
    frequency?: string;
    customIntervalDays?: number | null;
    dueDay?: number;
    startDate?: string;
    endDate?: string | null;
    accountId?: string | null;
    reminderDaysBefore?: number;
    notes?: string;
  }) => callCommand<RecurringExpenseRule>('create_recurring_rule', { input }),
  updateRecurringRule: (input: {
    id: string;
    name?: string;
    amount?: number;
    currency?: string;
    category?: string;
    entity?: string;
    frequency?: string;
    customIntervalDays?: number | null;
    dueDay?: number;
    startDate?: string;
    endDate?: string | null;
    accountId?: string | null;
    status?: string;
    reminderDaysBefore?: number;
    notes?: string;
  }) => callCommand<RecurringExpenseRule>('update_recurring_rule', { input }),
  deleteRecurringRule: (id: string) =>
    callCommand<void>('delete_recurring_rule', { id }),
  deleteBillOccurrence: (id: string) =>
    callCommand<void>('delete_bill_occurrence', { id }),
  markBillPaid: (input: {
    billId: string;
    paidDate?: string;
    accountId?: string | null;
  }) => callCommand<BillOccurrence>('mark_bill_paid', { input }),
  undoBillPayment: (billId: string) =>
    callCommand<BillOccurrence>('undo_bill_payment', { billId }),
  refreshFxRate: () =>
    callCommand<ExchangeRateInfo>('refresh_fx_rate'),
  updateFxSettings: (displayCurrency: string, apiUrl?: string) =>
    callCommand<FxSettings>('update_fx_settings', {
      displayCurrency,
      apiUrl: apiUrl ?? null,
    }),

  // Google AI Studio (Gemini API)
  getAiConfig: () => callCommand<AiConfig>('get_ai_config'),
  saveGeminiApiKey: (apiKey: string) =>
    callCommand<AiHealth>('save_gemini_api_key', { apiKey }),
  clearGeminiApiKey: () => callCommand<void>('clear_gemini_api_key'),
  saveAiModels: (fastModel: string, deepModel: string) =>
    callCommand<AiConfig>('save_ai_models', { fastModel, deepModel }),
  checkAiHealth: (model?: string) =>
    callCommand<AiHealth>('check_ai_health', {
      model: model ?? null,
    }),
  listAiConversations: () =>
    callCommand<AiConversation[]>('list_ai_conversations'),
  createAiConversation: (title?: string, model?: string) =>
    callCommand<AiConversation>('create_ai_conversation', {
      title: title ?? null,
      model: model ?? null,
    }),
  getAiMessages: (conversationId: string) =>
    callCommand<AiMessage[]>('get_ai_messages', { conversationId }),
  deleteAiConversation: (id: string) =>
    callCommand<void>('delete_ai_conversation', { id }),
  renameAiConversation: (id: string, title: string) =>
    callCommand<AiConversation>('rename_ai_conversation', { id, title }),
  pinAiConversation: (id: string, pinned: boolean) =>
    callCommand<AiConversation>('pin_ai_conversation', { id, pinned }),
  searchAiConversations: (query: string) =>
    callCommand<AiConversation[]>('search_ai_conversations', { query }),
  cancelAiRequest: (conversationId?: string) =>
    callCommand<boolean>('cancel_ai_request', { conversationId }),
  sendAiMessage: (
    content: string,
    conversationId?: string,
    model?: string,
    regenerate?: boolean,
    intelligenceMode?: string,
    operationId?: string,
    parentMessageId?: string
  ) =>
    callCommand<SendAiMessageResult>('send_ai_message', {
      content,
      conversationId: conversationId ?? null,
      model: model ?? null,
      regenerate: regenerate ?? false,
      intelligenceMode: intelligenceMode ?? 'auto',
      operationId: operationId ?? null,
      parentMessageId: parentMessageId ?? null,
    }),
  listAiProposals: (status?: string) =>
    callCommand<AiProposal[]>('list_ai_proposals', {
      status: status ?? null,
    }),
  getAiProposal: (id: string) =>
    callCommand<AiProposal>('get_ai_proposal', { id }),
  approveAiProposal: (id: string) =>
    callCommand<AiProposal>('approve_ai_proposal', { id }),
  rejectAiProposal: (id: string) =>
    callCommand<AiProposal>('reject_ai_proposal', { id }),
  undoSoftDelete: (entityType: string, id: string) =>
    callCommand<string>('undo_soft_delete', { entityType, id }),

  // Google OAuth (Milestone 3B-2)
  connectGoogle: () => callCommand<GoogleAuthStatus>('connect_google'),
  getGoogleAuthStatus: () =>
    callCommand<GoogleAuthStatus>('get_google_auth_status'),
  disconnectGoogle: () => callCommand<GoogleAuthStatus>('disconnect_google'),
  refreshGoogleAuth: () =>
    callCommand<GoogleAuthStatus>('refresh_google_auth'),

  // Google Calendar Sync (Milestone 3B-3)
  listGoogleCalendars: () =>
    callCommand<GoogleCalendarInfo[]>('list_google_calendars'),
  selectGoogleCalendar: (calendarId: string, calendarName: string) =>
    callCommand<CalendarSyncStatus>('select_google_calendar', {
      calendarId,
      calendarName,
    }),
  getCalendarSyncStatus: () =>
    callCommand<CalendarSyncStatus>('get_calendar_sync_status'),
  syncGoogleCalendar: () =>
    callCommand<CalendarSyncSummary>('sync_google_calendar'),
  listGoogleTaskLists: () =>
    callCommand<GoogleTaskListInfo[]>('list_google_task_lists'),
  configureTaskSync: (enabled: boolean, selectedLists: GoogleTaskListInfo[]) =>
    callCommand<TaskSyncStatus>('configure_task_sync', { enabled, selectedLists }),
  getTaskSyncStatus: () =>
    callCommand<TaskSyncStatus>('get_task_sync_status'),
  syncGoogleTasks: () =>
    callCommand<TaskSyncSummary>('sync_google_tasks'),
  listSyncConflicts: () =>
    callCommand<SyncConflictItem[]>('list_sync_conflicts'),
  resolveSyncConflict: (conflictId: string, resolution: 'keep_local' | 'keep_remote') =>
    callCommand<void>('resolve_sync_conflict', { conflictId, resolution }),

  // Google Drive Strict Single-Folder Access
  getDriveStatus: () => callCommand<DriveStatus>('get_drive_status'),
  listAccessibleDriveFolders: () =>
    callCommand<DriveItem[]>('list_accessible_drive_folders'),
  selectDriveRootFolder: (folderId: string) =>
    callCommand<DriveStatus>('select_drive_root_folder', { folderId }),
  createDriveRootFolder: (name: string) =>
    callCommand<DriveStatus>('create_drive_root_folder', { name }),
  listDriveFolder: (folderId?: string) =>
    callCommand<DriveItem[]>('list_drive_folder', { folderId: folderId ?? null }),
  searchDriveFiles: (query: string) =>
    callCommand<DriveItem[]>('search_drive_files', { query }),
  readDriveFile: (fileId: string) =>
    callCommand<string>('read_drive_file', { fileId }),
  createDriveSubfolder: (parentFolderId: string | undefined, name: string) =>
    callCommand<DriveItem>('create_drive_subfolder', {
      parentFolderId: parentFolderId ?? null,
      name,
    }),
  uploadDriveFile: (
    parentFolderId: string | undefined,
    name: string,
    mimeType: string | undefined,
    contentBase64: string
  ) =>
    callCommand<DriveItem>('upload_drive_file', {
      parentFolderId: parentFolderId ?? null,
      name,
      mimeType: mimeType ?? null,
      contentBase64,
    }),
  renameDriveItem: (itemId: string, newName: string) =>
    callCommand<DriveItem>('rename_drive_item', { itemId, newName }),
  moveDriveItem: (itemId: string, destinationFolderId: string) =>
    callCommand<DriveItem>('move_drive_item', {
      itemId,
      destinationFolderId,
    }),
  copyDriveItem: (itemId: string, destinationFolderId: string) =>
    callCommand<DriveItem>('copy_drive_item', {
      itemId,
      destinationFolderId,
    }),
  downloadDriveFile: (fileId: string) =>
    callCommand<DriveDownloadedFile>('download_drive_file', { fileId }),
  deleteDriveItem: (itemId: string) =>
    callCommand<void>('delete_drive_item', { itemId }),

  // User Profile & AI Context (Milestone 3E-1)
  getUserProfile: () => callCommand<UserProfile>('get_user_profile'),
  saveUserProfile: (input: SaveUserProfileInput) =>
    callCommand<UserProfile>('save_user_profile', { input }),
  clearUserProfile: () => callCommand<UserProfile>('clear_user_profile'),

  // Data & Storage Management (Milestone 3E-4)
  getStorageStats: () => callCommand<StorageStats>('get_storage_stats'),
  exportNexusJsonDialog: () =>
    callCommand<string | null>('export_nexus_json_dialog'),
  createSqliteBackupDialog: () =>
    callCommand<string | null>('create_sqlite_backup_dialog'),
  validateNexusBackup: (rawJson: string) =>
    callCommand<NexusBackupPreview>('validate_nexus_backup', { rawJson }),
  restoreNexusBackup: (rawJson: string) =>
    callCommand<RestoreSummary>('restore_nexus_backup', { rawJson }),
  clearAiChatHistory: () =>
    callCommand<[number, number]>('clear_ai_chat_history'),
  resetNexusLocalData: (confirmation: string) =>
    callCommand<void>('reset_nexus_local_data', { confirmation }),

  // Local PC Access (Milestone 3E-5)
  pickLocalFolder: () => callCommand<string | null>('pick_local_folder'),
  listLocalFolders: () => callCommand<LocalAllowedFolder[]>('list_local_folders'),
  addLocalFolder: (path: string, label?: string) =>
    callCommand<LocalAllowedFolder>('add_local_folder', { path, label: label ?? null }),
  updateLocalFolder: (id: string, label?: string, enabled?: boolean) =>
    callCommand<LocalAllowedFolder>('update_local_folder', {
      id,
      label: label ?? null,
      enabled: enabled ?? null,
    }),
  removeLocalFolder: (id: string) =>
    callCommand<void>('remove_local_folder', { id }),
  listLocalFileAuditLogs: (limit?: number) =>
    callCommand<FileAuditEntry[]>('list_local_file_audit_logs', { limit: limit ?? 25 }),

  // Proactive AI Dashboard Briefing (Milestone 3E-6)
  getDashboardBriefing: (forceRefresh?: boolean) =>
    callCommand<DashboardBriefing>('get_dashboard_briefing', {
      forceRefresh: forceRefresh ?? false,
    }),

  // Local AI Usage & Token Monitor
  getAiUsageSummary: () =>
    callCommand<AiUsageSummary>('get_ai_usage_summary'),

  // Dedicated Persistent Memory Engine
  listMemories: (category?: string, query?: string) =>
    callCommand<MemoryRecord[]>('list_memories', {
      category: category ?? null,
      query: query ?? null,
    }),
  createMemory: (input: CreateMemoryInput) =>
    callCommand<MemoryRecord>('create_memory', { input }),
  updateMemory: (input: UpdateMemoryInput) =>
    callCommand<MemoryRecord>('update_memory', { input }),
  deleteMemory: (id: string) =>
    callCommand<void>('delete_memory', { id }),
  clearAllMemories: () =>
    callCommand<number>('clear_all_memories'),
  listMemoryEntities: () =>
    callCommand<MemoryEntity[]>('list_memory_entities'),
  getMemorySettings: () =>
    callCommand<MemorySettings>('get_memory_settings'),
  updateMemorySettings: (autoSuggest: boolean) =>
    callCommand<MemorySettings>('update_memory_settings', { autoSuggest }),
  importMemoriesFromNotes: () =>
    callCommand<ImportMemoriesResult>('import_memories_from_notes'),
};
