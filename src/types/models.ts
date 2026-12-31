export type PriorityLevel = 'low' | 'normal' | 'high';
export type WorkStatus = 'pending' | 'in_progress' | 'completed';
export type ProjectStatus = 'Planning' | 'Active' | 'On Hold' | 'Completed';
export type EventType =
  | 'meeting'
  | 'lecture'
  | 'focus'
  | 'reminder'
  | 'vacation'
  | 'leave'
  | 'travel'
  | 'exam'
  | 'availability';
export type EventKind = 'single' | 'duration';
export type EventAvailability = 'busy' | 'free' | 'out_of_office';

export interface Project {
  id: string;
  name: string;
  description: string;
  phase: string;
  status: ProjectStatus;
  priority: PriorityLevel;
  startDate: string | null;
  targetDeadline: string | null;
  color: string;
  archived: boolean;
  totalTasks: number;
  completedTasks: number;
  totalMilestones: number;
  completedMilestones: number;
  progress: number;
  createdAt: string;
  updatedAt: string;
}

export interface CreateProjectInput {
  name: string;
  description?: string;
  phase?: string;
  status?: ProjectStatus;
  priority?: PriorityLevel;
  startDate?: string | null;
  targetDeadline?: string | null;
  color?: string;
}

export interface UpdateProjectInput {
  id: string;
  name?: string;
  description?: string;
  phase?: string;
  status?: ProjectStatus;
  priority?: PriorityLevel;
  startDate?: string | null;
  targetDeadline?: string | null;
  color?: string;
  archived?: boolean;
}

export interface ProjectMilestone {
  id: string;
  projectId: string;
  title: string;
  completed: boolean;
  dueAt: string | null;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
}

export interface CreateMilestoneInput {
  projectId: string;
  title: string;
  dueAt?: string | null;
  sortOrder?: number;
}

export interface UpdateMilestoneInput {
  id: string;
  title?: string;
  completed?: boolean;
  dueAt?: string | null;
  sortOrder?: number;
}

export interface Task {
  id: string;
  projectId: string | null;
  projectName: string | null;
  title: string;
  description: string;
  category: string;
  priority: PriorityLevel;
  status: WorkStatus;
  dueAt: string | null;
  completedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface CreateTaskInput {
  projectId?: string | null;
  title: string;
  description?: string;
  category?: string;
  priority?: PriorityLevel;
  dueAt?: string | null;
}

export interface UpdateTaskInput {
  id: string;
  projectId?: string | null;
  title?: string;
  description?: string;
  category?: string;
  priority?: PriorityLevel;
  status?: WorkStatus;
  dueAt?: string | null;
}

export interface CalendarEvent {
  id: string;
  title: string;
  description: string;
  startAt: string;
  endAt: string | null;
  location: string;
  eventType: EventType;
  eventKind: EventKind;
  availability: EventAvailability;
  allDay: boolean;
  projectId: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface CreateEventInput {
  title: string;
  description?: string;
  startAt: string;
  endAt?: string | null;
  location?: string;
  eventType?: EventType;
  eventKind?: EventKind;
  availability?: EventAvailability;
  allDay?: boolean;
  projectId?: string | null;
}

export interface UpdateEventInput {
  id: string;
  title?: string;
  description?: string;
  startAt?: string;
  endAt?: string | null;
  location?: string;
  eventType?: EventType;
  eventKind?: EventKind;
  availability?: EventAvailability;
  allDay?: boolean;
  projectId?: string | null;
}

export type MemoryCategory =
  | 'personal'
  | 'people'
  | 'business'
  | 'client'
  | 'project'
  | 'date'
  | 'preference'
  | 'plan';

export interface MemoryRecord {
  id: string;
  category: MemoryCategory;
  subject: string;
  fact: string;
  sourceType: 'conversation' | 'note' | 'profile' | 'manual';
  sourceId: string | null;
  sourceLabel: string;
  sourceAvailable: boolean;
  confidence: 'verified' | 'suggested' | 'conflict';
  createdAt: string;
  updatedAt: string;
}

export interface CreateMemoryInput {
  category: MemoryCategory;
  subject: string;
  fact: string;
  sourceType?: 'conversation' | 'note' | 'profile' | 'manual';
  sourceId?: string | null;
  sourceLabel?: string;
  confidence?: 'verified' | 'suggested' | 'conflict';
}

export interface UpdateMemoryInput {
  id: string;
  category?: MemoryCategory;
  subject?: string;
  fact?: string;
  confidence?: 'verified' | 'suggested' | 'conflict';
}

export interface MemoryEntity {
  id: string;
  name: string;
  entityType: 'person' | 'business' | 'client' | 'project' | 'place' | 'concept';
  summary: string;
  attributesJson: string;
  createdAt: string;
  updatedAt: string;
}

export interface MemorySettings {
  autoSuggest: boolean;
  updatedAt: string;
}

export interface ImportMemoriesResult {
  importedCount: number;
  skippedDuplicates: number;
  entityCount: number;
}

export interface Note {
  id: string;
  title: string;
  content: string;
  folder: string;
  pinned: boolean;
  projectId: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface CreateNoteInput {
  title: string;
  content?: string;
  folder?: string;
  pinned?: boolean;
  projectId?: string | null;
}

export interface UpdateNoteInput {
  id: string;
  title?: string;
  content?: string;
  folder?: string;
  pinned?: boolean;
  projectId?: string | null;
}

export interface ActivityLogEntry {
  id: string;
  action: string;
  entityType: string;
  entityTitle: string;
  createdAt: string;
}

export interface DashboardOverview {
  deadlinesToday: number;
  pendingTasksCount: number;
  meetingsToday: number;
  pendingWorks: Task[];
  todayEvents: CalendarEvent[];
  recentActivity: ActivityLogEntry[];
  tasks: Task[];
  projects: Project[];
}

export interface AiHealth {
  state?: 'starting' | 'ready' | 'reconnecting' | 'unavailable';
  provider?: string;
  reachable: boolean;
  endpoint: string;
  defaultModel: string;
  deepModel?: string;
  modelAvailable: boolean;
  availableModels: string[];
  apiKeyConfigured?: boolean;
  apiKeyMasked?: string | null;
  error: string | null;
}

export interface AiConfig {
  provider: string;
  apiKeyConfigured: boolean;
  apiKeyMasked: string | null;
  fastModel: string;
  deepModel: string;
}

export interface ProviderConfigInfo {
  id: string;
  label: string;
  configured: boolean;
  maskedKey: string | null;
  defaultModel: string;
  keyUrl: string;
  keyPlaceholder: string;
}

export interface AvailableModelOption {
  provider: string;
  providerLabel: string;
  modelId: string;
  spec: string;
}

export interface ProviderRateLimit {
  provider: string;
  providerLabel: string;
  requestsLimit: number | null;
  requestsRemaining: number | null;
  requestsReset: string | null;
  tokensLimit: number | null;
  tokensRemaining: number | null;
  tokensReset: string | null;
  rpmUsed60s: number;
  tpmUsed60s: number;
  avgLatencyMs: number;
  lastUpdatedAt: string | null;
}

// ============================================================================
// FINANCE & PERSONAL CFO
// ============================================================================

export interface FinanceAccount {
  id: string;
  name: string;
  accountType: string;
  currency: string;
  balance: number;
  entity: string;
  notes: string;
  createdAt: string;
  updatedAt: string;
}

export interface FinanceTransaction {
  id: string;
  accountId: string | null;
  accountName: string | null;
  txType: 'income' | 'expense' | 'expected_income' | string;
  amount: number;
  currency: string;
  category: string;
  description: string;
  entity: string;
  txDate: string;
  status: 'completed' | 'pending' | 'expected' | string;
  isRecurring: boolean;
  recurringInterval: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface FinanceLoan {
  id: string;
  direction: 'owed_by_me' | 'owed_to_me' | string;
  counterparty: string;
  principalAmount: number;
  remainingAmount: number;
  currency: string;
  dueDate: string | null;
  entity: string;
  status: 'active' | 'paid' | 'overdue' | string;
  notes: string;
  createdAt: string;
  updatedAt: string;
}

export interface FinanceBudget {
  id: string;
  category: string;
  currency: string;
  monthlyLimit: number;
  entity: string;
  spentThisMonth: number;
  createdAt: string;
  updatedAt: string;
}

export interface CurrencySummary {
  currency: string;
  availableBalance: number;
  monthlyIncome: number;
  monthlyExpenses: number;
  expectedIncome: number;
  upcomingObligations: number;
  outstandingDebt: number;
  receivableLoans: number;
  projectedEomActual: number;
  projectedEomWithExpected: number;
  shortageAmount: number;
  cashFlowStatus: string;
}

export interface FinanceAlert {
  id: string;
  severity: 'critical' | 'warning' | 'info' | string;
  alertType: string;
  title: string;
  detail: string;
  currency: string | null;
  amount: number | null;
}

export interface DailyFinancialBriefing {
  greetingLine: string;
  summaryLines: string[];
  upcomingObligations: string[];
  statusMessage: string;
  priorityAction: string;
  hasShortage: boolean;
  hasData: boolean;
}

export interface FinanceOverview {
  hasData: boolean;
  currencies: CurrencySummary[];
  accounts: FinanceAccount[];
  upcomingPayments: FinanceTransaction[];
  loans: FinanceLoan[];
  budgets: FinanceBudget[];
  spendingByCategory: { category: string; currency: string; amount: number }[];
  entitySummaries: {
    entity: string;
    currency: string;
    income: number;
    expenses: number;
    expectedIncome: number;
    net: number;
  }[];
  monthlyTrend: { month: string; currency: string; income: number; expenses: number }[];
  alerts: FinanceAlert[];
  briefing: DailyFinancialBriefing;
}

// ============================================================================
// BILLS, RECURRING EXPENSES & LIVE EXCHANGE RATES
// ============================================================================

export interface RecurringExpenseRule {
  id: string;
  name: string;
  amount: number;
  currency: string;
  category: string;
  entity: string;
  frequency: string;
  customIntervalDays: number | null;
  dueDay: number;
  startDate: string;
  endDate: string | null;
  accountId: string | null;
  accountName: string | null;
  status: 'active' | 'paused' | string;
  reminderDaysBefore: number;
  notes: string;
  createdAt: string;
  updatedAt: string;
}

export interface BillOccurrence {
  id: string;
  ruleId: string | null;
  name: string;
  amount: number;
  currency: string;
  category: string;
  entity: string;
  dueDate: string;
  frequency: string;
  status: 'unpaid' | 'paid' | string;
  displayStatus: 'paid' | 'due_today' | 'overdue' | 'upcoming' | string;
  paidDate: string | null;
  paidAccountId: string | null;
  paidAccountName: string | null;
  linkedTxId: string | null;
  exchangeRateAtPayment: number | null;
}

export interface ExchangeRateInfo {
  pair: string;
  rate: number | null;
  inverseRate: number | null;
  provider: string;
  fetchedAt: string | null;
  status: 'live' | 'cached' | 'unavailable' | string;
  error: string | null;
}

export interface FxSettings {
  baseCurrency: string;
  secondaryCurrency: string;
  displayCurrency: string;
  apiUrl: string;
  updatedAt: string;
}

export interface BillsDashboard {
  dueToday: BillOccurrence[];
  upcoming: BillOccurrence[];
  paidThisMonth: BillOccurrence[];
  overdue: BillOccurrence[];
  allBills: BillOccurrence[];
  rules: RecurringExpenseRule[];
  nextPaymentDue: BillOccurrence | null;
  monthlyRecurringAed: number;
  monthlyRecurringInr: number;
  paidThisMonthAed: number;
  paidThisMonthInr: number;
  upcomingTotalAed: number;
  upcomingTotalInr: number;
  overdueCount: number;
  exchangeRate: ExchangeRateInfo;
  fxSettings: FxSettings;
}

export interface AiConversation {
  id: string;
  title: string;
  model: string;
  pinned: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface AiMessage {
  id: string;
  conversationId: string;
  role: 'system' | 'user' | 'assistant';
  content: string;
  model: string | null;
  parentMessageId?: string | null;
  createdAt: string;
}

export interface AiProposal {
  id: string;
  conversationId: string;
  toolName: string;
  argumentsJson: string;
  summary: string;
  status: 'pending' | 'approved' | 'rejected' | 'executed' | 'failed';
  errorMessage: string | null;
  createdAt: string;
  resolvedAt: string | null;
}

export interface ExecutedAiAction {
  actionType: 'create' | 'update' | 'complete' | 'delete' | string;
  entityType: 'task' | 'event' | 'note' | 'project' | 'milestone' | string;
  entityId: string;
  title: string;
  summary: string;
  undoable: boolean;
  syncTarget?: 'google_tasks' | 'google_calendar' | null;
  syncStatus?: 'synced' | 'pending' | null;
}

export type IntelligenceMode = 'auto' | 'quick' | 'balanced' | 'deep';

export interface SendAiMessageResult {
  conversation: AiConversation;
  userMessage: AiMessage;
  assistantMessage: AiMessage;
  proposals: AiProposal[];
  executedActions: ExecutedAiAction[];
  resolvedMode?: 'quick' | 'balanced' | 'deep' | null;
}

export interface GoogleAuthStatus {
  connected: boolean;
  email: string | null;
  status: 'connected' | 'disconnected' | 'expired' | 'error';
  expiresAt: string | null;
  scopes: string[];
  hasClientConfig: boolean;
  error: string | null;
}

export interface GoogleCalendarInfo {
  id: string;
  summary: string;
  primary: boolean;
  timeZone: string | null;
  accessRole: string | null;
}

export interface CalendarSyncStatus {
  selectedCalendarId: string | null;
  selectedCalendarName: string | null;
  status: 'idle' | 'syncing' | 'error';
  lastSyncedAt: string | null;
  lastError: string | null;
  pendingPushCount: number;
  conflictCount: number;
}

export interface CalendarSyncSummary {
  pulledCount: number;
  pushedCount: number;
  deletedCount: number;
  conflictCount: number;
  fullResync: boolean;
  status: CalendarSyncStatus;
}

export interface GoogleTaskListInfo {
  id: string;
  title: string;
  updated?: string | null;
}

export interface TaskSyncStatus {
  enabled: boolean;
  selectedLists: GoogleTaskListInfo[];
  status: 'idle' | 'syncing' | 'error' | string;
  lastSyncedAt?: string | null;
  lastError?: string | null;
  pendingPushCount: number;
  conflictCount: number;
}

export interface TaskSyncSummary {
  pulledCount: number;
  pushedCount: number;
  deletedCount: number;
  conflictCount: number;
  fullResync: boolean;
  status: TaskSyncStatus;
}

export interface SyncConflictItem {
  id: string;
  entityType: 'task' | 'event' | string;
  localId: string;
  remoteId: string;
  localSnapshotJson: string;
  remoteSnapshotJson: string;
  detectedAt: string;
}

export interface DriveStatus {
  connected: boolean;
  hasDriveScope: boolean;
  accountEmail?: string | null;
  rootFolderId?: string | null;
  rootFolderName?: string | null;
  lastError?: string | null;
}

export interface DriveItem {
  id: string;
  name: string;
  mimeType: string;
  isFolder: boolean;
  size?: number | null;
  modifiedTime?: string | null;
  parents: string[];
  webViewLink?: string | null;
}

export interface DriveDownloadedFile {
  name: string;
  mimeType: string;
  dataBase64: string;
}

export interface UserProfile {
  id: string;
  preferredName: string;
  workContext: string;
  goalsPriorities: string;
  interests: string;
  preferredLanguage: string;
  personalPreferences: string;
  additionalContext: string;
  enabled: boolean;
  updatedAt: string;
}

export interface SaveUserProfileInput {
  preferredName: string;
  workContext: string;
  goalsPriorities: string;
  interests: string;
  preferredLanguage: string;
  personalPreferences: string;
  additionalContext: string;
  enabled: boolean;
}

export interface StorageStats {
  dbSizeBytes: number;
  tasksCount: number;
  projectsCount: number;
  milestonesCount: number;
  notesCount: number;
  eventsCount: number;
  conversationsCount: number;
  messagesCount: number;
  indexedFilesCount: number;
  googleCalendarConnected: boolean;
  googleTasksConnected: boolean;
  googleDriveConnected: boolean;
}

export interface NexusBackupPreview {
  format: string;
  schemaVersion: number;
  exportedAt: string;
  projects: unknown[];
  milestones: unknown[];
  tasks: unknown[];
  events: unknown[];
  notes: unknown[];
  conversations: unknown[];
  messages: unknown[];
}

export interface RestoreSummary {
  projectsRestored: number;
  milestonesRestored: number;
  tasksRestored: number;
  eventsRestored: number;
  notesRestored: number;
  conversationsRestored: number;
  messagesRestored: number;
}

export interface LocalAllowedFolder {
  id: string;
  label: string;
  path: string;
  enabled: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface FileAuditEntry {
  id: string;
  operation: string;
  targetPath: string;
  status: string;
  details: string | null;
  createdAt: string;
}

export interface BriefingSuggestion {
  id: string;
  title: string;
  detail: string;
  actionLabel: string;
  targetSection: 'tasks' | 'calendar' | 'projects' | 'notes' | 'ai';
  priority: 'high' | 'normal';
}

export interface DashboardBriefing {
  paragraphs: string[];
  suggestions: BriefingSuggestion[];
  greetingPeriod: string;
  localDate: string;
  generatedAt: string;
  source: 'ai' | 'cache' | 'fallback';
  fingerprint: string;
  error: string | null;
}

export interface AiUsageEntry {
  id: string;
  requestId: string;
  conversationId: string | null;
  attemptIndex: number;
  model: string;
  inputTokens: number | null;
  outputTokens: number | null;
  totalTokens: number | null;
  metadataAvailable: boolean;
  status: 'success' | 'failed' | 'cancelled' | 'empty';
  durationMs: number;
  createdAt: string;
}

export interface AiHourlyBucket {
  hourLabel: string;
  tokens: number;
  requests: number;
}

export interface AiUsagePeriodStats {
  period: string;
  inputTokens: number;
  outputTokens: number;
  totalTokens: number;
  successfulRequests: number;
  failedRequests: number;
  totalAttempts: number;
  avgTokensPerRequest: number;
  untrackedCount: number;
}

export interface AiUsageSummary {
  today: AiUsagePeriodStats;
  last24h: AiUsagePeriodStats;
  last7d: AiUsagePeriodStats;
  hourly24h: AiHourlyBucket[];
  recentHistory: AiUsageEntry[];
}
