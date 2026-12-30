import { useCallback, useEffect, useRef, useState } from 'react';
import {
  AlertCircle,
  AlertTriangle,
  Calendar,
  CheckCircle2,
  CheckSquare,
  Database,
  Download,
  FolderOpen,
  FolderPlus,
  HardDrive,
  KeyRound,
  LogOut,
  Pencil,
  RefreshCw,
  ShieldCheck,
  Trash2,
  Upload,
  User,
  X,
  Check,
} from 'lucide-react';
import { getErrorMessage, nexusApi } from '../../services/api';
import type {
  CalendarSyncStatus,
  GoogleAuthStatus,
  GoogleCalendarInfo,
  GoogleTaskListInfo,
  LocalAllowedFolder,
  NexusBackupPreview,
  SaveUserProfileInput,
  StorageStats,
  SyncConflictItem,
  TaskSyncStatus,
} from '../../types/models';
import { formatRelativeTime } from '../../utils/dateFormat';
import { AiApiSection } from './AiApiSection';
import { MemoryCentreSection } from './MemoryCentreSection';

interface SettingsViewProps {
  onDataChanged: () => Promise<void>;
  onNotify: (msg: string) => void;
}

export function SettingsView({ onDataChanged, onNotify }: SettingsViewProps) {
  const [status, setStatus] = useState<GoogleAuthStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [connecting, setConnecting] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [confirmDisconnect, setConfirmDisconnect] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Local PC Access state (Milestone 3E-5)
  const [localFolders, setLocalFolders] = useState<LocalAllowedFolder[]>([]);
  const [addingLocalFolder, setAddingLocalFolder] = useState(false);
  const [editingFolderId, setEditingFolderId] = useState<string | null>(null);
  const [editingFolderLabel, setEditingFolderLabel] = useState('');
  const [removingFolderId, setRemovingFolderId] = useState<string | null>(null);

  // Google Calendar Sync state
  const [calendars, setCalendars] = useState<GoogleCalendarInfo[]>([]);
  const [loadingCalendars, setLoadingCalendars] = useState(false);
  const [calSyncStatus, setCalSyncStatus] = useState<CalendarSyncStatus | null>(
    null
  );
  const [syncingCalendar, setSyncingCalendar] = useState(false);
  const [calError, setCalError] = useState<string | null>(null);

  // Google Tasks Sync state
  const [taskLists, setTaskLists] = useState<GoogleTaskListInfo[]>([]);
  const [loadingTaskLists, setLoadingTaskLists] = useState(false);
  const [taskSyncStatus, setTaskSyncStatus] = useState<TaskSyncStatus | null>(
    null
  );
  const [syncingTasks, setSyncingTasks] = useState(false);
  const [taskError, setTaskError] = useState<string | null>(null);

  // Sync Conflicts state
  const [conflicts, setConflicts] = useState<SyncConflictItem[]>([]);
  const [resolvingConflictId, setResolvingConflictId] = useState<string | null>(
    null
  );

  // About Me & AI Context state
  const [profile, setProfile] = useState<SaveUserProfileInput>({
    preferredName: '',
    workContext: '',
    goalsPriorities: '',
    interests: '',
    preferredLanguage: 'Hinglish',
    personalPreferences: '',
    additionalContext: '',
    enabled: true,
  });
  const [savingProfile, setSavingProfile] = useState(false);
  const [confirmClearProfile, setConfirmClearProfile] = useState(false);

  // Data & Storage state (Milestone 3E-4)
  const [storageStats, setStorageStats] = useState<StorageStats | null>(null);
  const [storageBusy, setStorageBusy] = useState(false);
  const [storageError, setStorageError] = useState<string | null>(null);
  const [confirmClearChatOpen, setConfirmClearChatOpen] = useState(false);
  const [resetModalOpen, setResetModalOpen] = useState(false);
  const [resetInput, setResetInput] = useState('');
  const [resetFinalStep, setResetFinalStep] = useState(false);
  const [restorePreview, setRestorePreview] = useState<{
    rawJson: string;
    fileName: string;
    preview: NexusBackupPreview;
  } | null>(null);
  const restoreInputRef = useRef<HTMLInputElement>(null);

  const loadStorageStats = useCallback(async () => {
    try {
      const stats = await nexusApi.getStorageStats();
      setStorageStats(stats);
    } catch {
      // Ignore if Tauri runtime unavailable
    }
  }, []);

  const loadUserProfile = useCallback(async () => {
    try {
      const p = await nexusApi.getUserProfile();
      setProfile({
        preferredName: p.preferredName,
        workContext: p.workContext,
        goalsPriorities: p.goalsPriorities,
        interests: p.interests,
        preferredLanguage: p.preferredLanguage || 'Hinglish',
        personalPreferences: p.personalPreferences,
        additionalContext: p.additionalContext,
        enabled: p.enabled,
      });
    } catch {
      // Ignore if Tauri runtime unavailable
    }
  }, []);

  const loadConflicts = useCallback(async () => {
    try {
      const items = await nexusApi.listSyncConflicts();
      setConflicts(items);
    } catch {
      // Ignore if Tauri runtime unavailable
    }
  }, []);

  const loadLocalFolders = useCallback(async () => {
    try {
      const folders = await nexusApi.listLocalFolders();
      setLocalFolders(folders);
    } catch {
      // Ignore if Tauri runtime unavailable
    }
  }, []);

  const loadTasksState = useCallback(async (isConnected: boolean) => {
    try {
      const syncStatus = await nexusApi.getTaskSyncStatus();
      setTaskSyncStatus(syncStatus);
      setTaskError(syncStatus.lastError ?? null);
    } catch {
      // Ignore if Tauri runtime unavailable
    }

    if (!isConnected) {
      setTaskLists([]);
      return;
    }

    setLoadingTaskLists(true);
    try {
      const lists = await nexusApi.listGoogleTaskLists();
      setTaskLists(lists);
    } catch (err) {
      setTaskError(getErrorMessage(err));
    } finally {
      setLoadingTaskLists(false);
    }
  }, []);

  const loadCalendarState = useCallback(async (isConnected: boolean) => {
    try {
      const syncStatus = await nexusApi.getCalendarSyncStatus();
      setCalSyncStatus(syncStatus);
      setCalError(syncStatus.lastError);
    } catch {
      // Ignore if Tauri runtime unavailable
    }

    if (!isConnected) {
      setCalendars([]);
      return;
    }

    setLoadingCalendars(true);
    try {
      const list = await nexusApi.listGoogleCalendars();
      setCalendars(list);
    } catch (err) {
      setCalError(getErrorMessage(err));
    } finally {
      setLoadingCalendars(false);
    }
  }, []);

  const loadStatus = useCallback(async () => {
    setLoading(true);
    try {
      const res = await nexusApi.getGoogleAuthStatus();
      setStatus(res);
      setError(res.error);
      await Promise.all([
        loadCalendarState(res.connected),
        loadTasksState(res.connected),
        loadConflicts(),
        loadUserProfile(),
        loadStorageStats(),
        loadLocalFolders(),
      ]);
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [
    loadCalendarState,
    loadTasksState,
    loadConflicts,
    loadUserProfile,
    loadStorageStats,
    loadLocalFolders,
  ]);

  useEffect(() => {
    void loadStatus();
  }, [loadStatus]);

  const handleConnect = async () => {
    setConnecting(true);
    setError(null);
    try {
      const res = await nexusApi.connectGoogle();
      setStatus(res);
      await Promise.all([
        loadCalendarState(res.connected),
        loadTasksState(res.connected),
        loadConflicts(),
      ]);
      onNotify(
        res.email
          ? `Connected Google account (${res.email})`
          : 'Connected Google account'
      );
    } catch (err) {
      const msg = getErrorMessage(err);
      setError(msg);
      onNotify(msg);
    } finally {
      setConnecting(false);
    }
  };

  const handleRefresh = async () => {
    setRefreshing(true);
    setError(null);
    try {
      const res = await nexusApi.refreshGoogleAuth();
      setStatus(res);
      await Promise.all([
        loadCalendarState(res.connected),
        loadTasksState(res.connected),
        loadConflicts(),
      ]);
      onNotify('Google access token refreshed');
    } catch (err) {
      const msg = getErrorMessage(err);
      setError(msg);
      await loadStatus();
    } finally {
      setRefreshing(false);
    }
  };

  const handleDisconnect = async () => {
    setError(null);
    try {
      const res = await nexusApi.disconnectGoogle();
      setStatus(res);
      setConfirmDisconnect(false);
      setCalendars([]);
      setTaskLists([]);
      onNotify('Disconnected Google account');
    } catch (err) {
      setError(getErrorMessage(err));
    }
  };

  const handleSelectCalendar = async (calendarId: string) => {
    const chosen = calendars.find((c) => c.id === calendarId);
    if (!chosen) return;
    setCalError(null);
    try {
      const nextStatus = await nexusApi.selectGoogleCalendar(
        chosen.id,
        chosen.summary
      );
      setCalSyncStatus(nextStatus);
      onNotify(`Selected calendar "${chosen.summary}"`);
    } catch (err) {
      setCalError(getErrorMessage(err));
    }
  };

  const handleSyncCalendarNow = async () => {
    setSyncingCalendar(true);
    setCalError(null);
    try {
      const summary = await nexusApi.syncGoogleCalendar();
      setCalSyncStatus(summary.status);
      await onDataChanged();
      onNotify(
        `Synced: ${summary.pulledCount} pulled, ${summary.pushedCount} pushed${
          summary.conflictCount > 0
            ? `, ${summary.conflictCount} conflict(s)`
            : ''
        }`
      );
    } catch (err) {
      const msg = getErrorMessage(err);
      setCalError(msg);
      try {
        const s = await nexusApi.getCalendarSyncStatus();
        setCalSyncStatus(s);
      } catch {
        // Ignore
      }
      onNotify(msg);
    } finally {
      setSyncingCalendar(false);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-[10px]">
      <section
        className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-[25px]"
        style={{
          background: 'var(--bg-card)',
          border: 'var(--border-card)',
          backdropFilter: 'blur(var(--blur-card))',
          WebkitBackdropFilter: 'blur(var(--blur-card))',
        }}
      >
        <div
          className="flex h-[42px] shrink-0 items-center justify-between px-[18px]"
          style={{ background: 'var(--bg-card-header)' }}
        >
          <span className="text-[14px] font-medium text-white">
            Settings & Integrations
          </span>
        </div>

        <div className="nexus-scroll flex flex-1 flex-col gap-4 overflow-y-auto p-5">
          {/* Google Account Card */}
          <div className="rounded-[20px] border border-white/15 bg-[#222834]/90 p-5">
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div className="flex items-start gap-3">
                <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-white/15 bg-white/[0.08]">
                  <ShieldCheck className="h-5 w-5 text-[#A9BCE1]" />
                </div>
                <div>
                  <div className="flex items-center gap-2.5">
                    <h3 className="text-[16px] font-semibold text-white">
                      Google Account
                    </h3>
                    {!loading && status && (
                      <span
                        className={`rounded-full px-2.5 py-0.5 text-[11px] font-medium capitalize ${
                          status.connected && status.status === 'connected'
                            ? 'bg-emerald-500/20 text-emerald-300'
                            : status.status === 'expired'
                            ? 'bg-[#FFDA66]/20 text-[#FFDA66]'
                            : status.status === 'error'
                            ? 'bg-red-500/20 text-red-300'
                            : 'bg-white/10 text-white/65'
                        }`}
                      >
                        {status.status}
                      </span>
                    )}
                  </div>
                  <p className="mt-1 text-[13px] text-white/65">
                    Connect your Google account via OAuth 2.0 (PKCE). Refresh
                    tokens are stored securely in Windows Credential Manager.
                  </p>
                </div>
              </div>

              <div className="flex shrink-0 items-center gap-2">
                {status?.connected ? (
                  <>
                    <button
                      type="button"
                      onClick={handleRefresh}
                      disabled={refreshing}
                      className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/15 bg-white/[0.07] px-3 py-1.5 text-[12px] font-medium text-white transition-colors hover:bg-white/[0.14] disabled:opacity-50"
                    >
                      <RefreshCw
                        className={`h-3.5 w-3.5 ${
                          refreshing ? 'animate-spin' : ''
                        }`}
                      />
                      <span>{refreshing ? 'Refreshing…' : 'Refresh'}</span>
                    </button>

                    <button
                      type="button"
                      onClick={handleConnect}
                      disabled={connecting}
                      className="cursor-pointer rounded-full border border-white/20 bg-white/10 px-3 py-1.5 text-[12px] font-medium text-white transition-colors hover:bg-white/20 disabled:opacity-50"
                    >
                      {connecting ? 'Waiting for Browser…' : 'Reconnect'}
                    </button>

                    {confirmDisconnect ? (
                      <div className="flex items-center gap-1.5">
                        <button
                          type="button"
                          onClick={handleDisconnect}
                          className="cursor-pointer rounded-full bg-red-500/80 px-3 py-1.5 text-[12px] font-medium text-white hover:bg-red-500"
                        >
                          Confirm Disconnect
                        </button>
                        <button
                          type="button"
                          onClick={() => setConfirmDisconnect(false)}
                          className="cursor-pointer rounded-full bg-white/10 px-2.5 py-1.5 text-[12px] text-white/80 hover:bg-white/20"
                        >
                          Cancel
                        </button>
                      </div>
                    ) : (
                      <button
                        type="button"
                        onClick={() => setConfirmDisconnect(true)}
                        className="flex cursor-pointer items-center gap-1.5 rounded-full border border-red-400/25 bg-red-500/10 px-3 py-1.5 text-[12px] font-medium text-red-300 transition-colors hover:bg-red-500/20"
                      >
                        <LogOut className="h-3.5 w-3.5" />
                        <span>Disconnect</span>
                      </button>
                    )}
                  </>
                ) : (
                  <button
                    type="button"
                    onClick={handleConnect}
                    disabled={connecting || loading}
                    className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/25 bg-white/15 px-4 py-1.5 text-[12.5px] font-medium text-white transition-all hover:bg-white/25 active:scale-[0.98] disabled:opacity-50"
                  >
                    <KeyRound className="h-3.5 w-3.5 text-[#A9BCE1]" />
                    <span>
                      {connecting ? 'Waiting for Browser…' : 'Connect Google'}
                    </span>
                  </button>
                )}
              </div>
            </div>

            {error && (
              <div className="mt-4 flex items-center gap-2 rounded-[12px] border border-red-400/30 bg-red-500/15 px-3.5 py-2.5 text-[12.5px] text-red-200">
                <AlertCircle className="h-4 w-4 shrink-0" />
                <span>{error}</span>
              </div>
            )}

            {!loading && status && (
              <div className="mt-4 grid grid-cols-1 gap-3 border-t border-white/10 pt-4 sm:grid-cols-2">
                <div className="rounded-[14px] border border-white/10 bg-[#141B25]/70 p-3.5">
                  <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                    Connected Account
                  </span>
                  <div className="mt-1 flex items-center gap-2 text-[13.5px] font-medium text-white">
                    {status.connected && status.email ? (
                      <>
                        <CheckCircle2 className="h-4 w-4 text-emerald-400" />
                        <span>{status.email}</span>
                      </>
                    ) : (
                      <span className="text-white/55">Not connected</span>
                    )}
                  </div>
                </div>

                <div className="rounded-[14px] border border-white/10 bg-[#141B25]/70 p-3.5">
                  <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                    OAuth Client Config
                  </span>
                  <div className="mt-1 text-[13px] text-white/85">
                    {status.hasClientConfig
                      ? 'Desktop OAuth client JSON detected locally'
                      : 'Missing local api.json or google_oauth_client.json'}
                  </div>
                </div>
              </div>
            )}
          </div>

          {/* Google Calendar Two-Way Sync Card */}
          <div className="rounded-[20px] border border-white/15 bg-[#222834]/90 p-5">
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div className="flex items-start gap-3">
                <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-white/15 bg-white/[0.08]">
                  <Calendar className="h-5 w-5 text-[#A9BCE1]" />
                </div>
                <div>
                  <div className="flex items-center gap-2.5">
                    <h3 className="text-[16px] font-semibold text-white">
                      Google Calendar Two-Way Sync
                    </h3>
                    {calSyncStatus && (
                      <span
                        className={`rounded-full px-2.5 py-0.5 text-[11px] font-medium capitalize ${
                          calSyncStatus.status === 'error'
                            ? 'bg-red-500/20 text-red-300'
                            : calSyncStatus.status === 'syncing'
                            ? 'bg-[#FFDA66]/20 text-[#FFDA66]'
                            : 'bg-white/10 text-white/75'
                        }`}
                      >
                        {calSyncStatus.status}
                      </span>
                    )}
                  </div>
                  <p className="mt-1 text-[13px] text-white/65">
                    Choose a Google Calendar to synchronize two-way with your
                    local NEXUS SQLite schedule.
                  </p>
                </div>
              </div>

              <button
                type="button"
                onClick={handleSyncCalendarNow}
                disabled={
                  !status?.connected ||
                  !calSyncStatus?.selectedCalendarId ||
                  syncingCalendar
                }
                className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/25 bg-white/15 px-4 py-1.5 text-[12.5px] font-medium text-white transition-all hover:bg-white/25 active:scale-[0.98] disabled:cursor-default disabled:opacity-45"
              >
                <RefreshCw
                  className={`h-3.5 w-3.5 ${
                    syncingCalendar ? 'animate-spin' : ''
                  }`}
                />
                <span>{syncingCalendar ? 'Syncing…' : 'Sync Now'}</span>
              </button>
            </div>

            {calError && (
              <div className="mt-4 flex items-center gap-2 rounded-[12px] border border-red-400/30 bg-red-500/15 px-3.5 py-2.5 text-[12.5px] text-red-200">
                <AlertCircle className="h-4 w-4 shrink-0" />
                <span>{calError}</span>
              </div>
            )}

            <div className="mt-4 grid grid-cols-1 gap-3 border-t border-white/10 pt-4 sm:grid-cols-2">
              <label className="flex flex-col gap-1.5 rounded-[14px] border border-white/10 bg-[#141B25]/70 p-3.5">
                <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                  Synchronized Calendar
                </span>
                {!status?.connected ? (
                  <span className="text-[13px] text-white/50">
                    Connect Google account first
                  </span>
                ) : loadingCalendars ? (
                  <span className="text-[13px] text-white/55">
                    Loading Google Calendars…
                  </span>
                ) : (
                  <select
                    aria-label="Select Google Calendar"
                    value={calSyncStatus?.selectedCalendarId ?? ''}
                    onChange={(e) => handleSelectCalendar(e.target.value)}
                    className="cursor-pointer rounded-[10px] border border-white/15 bg-[#222834] px-3 py-1.5 text-[13px] text-white focus:outline-none"
                  >
                    <option value="" disabled className="bg-[#141B25]">
                      Select a calendar…
                    </option>
                    {calendars.map((c) => (
                      <option key={c.id} value={c.id} className="bg-[#141B25]">
                        {c.summary}
                        {c.primary ? ' (Primary)' : ''}
                      </option>
                    ))}
                  </select>
                )}
              </label>

              <div className="flex flex-col justify-between rounded-[14px] border border-white/10 bg-[#141B25]/70 p-3.5">
                <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                  Sync Details
                </span>
                <div className="mt-1 flex flex-col gap-0.5 text-[12.5px] text-white/80">
                  <span>
                    Last synced:{' '}
                    {calSyncStatus?.lastSyncedAt
                      ? formatRelativeTime(calSyncStatus.lastSyncedAt)
                      : 'Never'}
                  </span>
                  <span className="text-white/55">
                    Pending push: {calSyncStatus?.pendingPushCount ?? 0} •
                    Conflicts: {calSyncStatus?.conflictCount ?? 0}
                  </span>
                </div>
              </div>
            </div>
          </div>

          {/* Google Tasks Two-Way Sync Card */}
          <div className="rounded-[20px] border border-white/15 bg-[#222834]/90 p-5">
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div className="flex items-start gap-3">
                <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-white/15 bg-white/[0.08]">
                  <CheckSquare className="h-5 w-5 text-[#A9BCE1]" />
                </div>
                <div>
                  <div className="flex items-center gap-2.5">
                    <h3 className="text-[16px] font-semibold text-white">
                      Google Tasks Two-Way Sync
                    </h3>
                    {taskSyncStatus && (
                      <span
                        className={`rounded-full px-2.5 py-0.5 text-[11px] font-medium capitalize ${
                          taskSyncStatus.status === 'error'
                            ? 'bg-red-500/20 text-red-300'
                            : taskSyncStatus.status === 'syncing'
                            ? 'bg-[#FFDA66]/20 text-[#FFDA66]'
                            : 'bg-white/10 text-white/75'
                        }`}
                      >
                        {taskSyncStatus.status}
                      </span>
                    )}
                  </div>
                  <p className="mt-1 text-[13px] text-white/65">
                    Select one or more Google Task Lists to synchronize two-way
                    while preserving NEXUS priority, projects, and exact due
                    times.
                  </p>
                </div>
              </div>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={async () => {
                    const nextEnabled = !(taskSyncStatus?.enabled ?? false);
                    setTaskError(null);
                    try {
                      const next = await nexusApi.configureTaskSync(
                        nextEnabled,
                        taskSyncStatus?.selectedLists ?? []
                      );
                      setTaskSyncStatus(next);
                      onNotify(
                        nextEnabled
                          ? 'Google Tasks sync enabled'
                          : 'Google Tasks sync paused'
                      );
                    } catch (err) {
                      setTaskError(getErrorMessage(err));
                    }
                  }}
                  disabled={!status?.connected}
                  className={`cursor-pointer rounded-full border px-3.5 py-1.5 text-[12.5px] font-medium transition-all active:scale-[0.98] disabled:cursor-default disabled:opacity-45 ${
                    taskSyncStatus?.enabled
                      ? 'border-emerald-400/35 bg-emerald-500/20 text-emerald-200 hover:bg-emerald-500/30'
                      : 'border-white/20 bg-white/10 text-white/80 hover:bg-white/20'
                  }`}
                >
                  {taskSyncStatus?.enabled ? 'Sync Enabled' : 'Enable Sync'}
                </button>

                <button
                  type="button"
                  onClick={async () => {
                    setSyncingTasks(true);
                    setTaskError(null);
                    try {
                      const summary = await nexusApi.syncGoogleTasks();
                      setTaskSyncStatus(summary.status);
                      await Promise.all([onDataChanged(), loadConflicts()]);
                      onNotify(
                        `Tasks synced: ${summary.pulledCount} pulled, ${summary.pushedCount} pushed, ${summary.deletedCount} deleted`
                      );
                    } catch (err) {
                      const msg = getErrorMessage(err);
                      setTaskError(msg);
                      onNotify(msg);
                    } finally {
                      setSyncingTasks(false);
                    }
                  }}
                  disabled={
                    !status?.connected ||
                    !taskSyncStatus?.enabled ||
                    (taskSyncStatus?.selectedLists.length ?? 0) === 0 ||
                    syncingTasks
                  }
                  className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/25 bg-white/15 px-4 py-1.5 text-[12.5px] font-medium text-white transition-all hover:bg-white/25 active:scale-[0.98] disabled:cursor-default disabled:opacity-45"
                >
                  <RefreshCw
                    className={`h-3.5 w-3.5 ${
                      syncingTasks ? 'animate-spin' : ''
                    }`}
                  />
                  <span>{syncingTasks ? 'Syncing…' : 'Sync Now'}</span>
                </button>
              </div>
            </div>

            {taskError && (
              <div className="mt-4 flex items-center gap-2 rounded-[12px] border border-red-400/30 bg-red-500/15 px-3.5 py-2.5 text-[12.5px] text-red-200">
                <AlertCircle className="h-4 w-4 shrink-0" />
                <span>{taskError}</span>
              </div>
            )}

            <div className="mt-4 grid grid-cols-1 gap-3 border-t border-white/10 pt-4 sm:grid-cols-2">
              <div className="flex flex-col gap-2 rounded-[14px] border border-white/10 bg-[#141B25]/70 p-3.5">
                <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                  Synchronized Task Lists
                </span>
                {!status?.connected ? (
                  <span className="text-[13px] text-white/50">
                    Connect Google account first
                  </span>
                ) : loadingTaskLists ? (
                  <span className="text-[13px] text-white/55">
                    Loading Google Task Lists…
                  </span>
                ) : taskLists.length === 0 ? (
                  <span className="text-[13px] text-white/50">
                    No Google Task Lists found
                  </span>
                ) : (
                  <div className="flex max-h-[120px] flex-col gap-1.5 overflow-y-auto pr-1">
                    {taskLists.map((list) => {
                      const isChecked = (
                        taskSyncStatus?.selectedLists ?? []
                      ).some((l) => l.id === list.id);
                      return (
                        <label
                          key={list.id}
                          className="flex cursor-pointer items-center gap-2 rounded-[8px] px-2 py-1 text-[13px] text-white/85 transition-colors hover:bg-white/[0.06]"
                        >
                          <input
                            type="checkbox"
                            checked={isChecked}
                            onChange={async () => {
                              const current =
                                taskSyncStatus?.selectedLists ?? [];
                              const nextLists = isChecked
                                ? current.filter((l) => l.id !== list.id)
                                : [...current, list];
                              setTaskError(null);
                              try {
                                const nextStatus =
                                  await nexusApi.configureTaskSync(
                                    taskSyncStatus?.enabled ?? true,
                                    nextLists
                                  );
                                setTaskSyncStatus(nextStatus);
                              } catch (err) {
                                setTaskError(getErrorMessage(err));
                              }
                            }}
                            className="h-3.5 w-3.5 cursor-pointer accent-[#A9BCE1]"
                          />
                          <span className="truncate">{list.title}</span>
                        </label>
                      );
                    })}
                  </div>
                )}
              </div>

              <div className="flex flex-col justify-between rounded-[14px] border border-white/10 bg-[#141B25]/70 p-3.5">
                <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                  Sync Details
                </span>
                <div className="mt-1 flex flex-col gap-0.5 text-[12.5px] text-white/80">
                  <span>
                    Last synced:{' '}
                    {taskSyncStatus?.lastSyncedAt
                      ? formatRelativeTime(taskSyncStatus.lastSyncedAt)
                      : 'Never'}
                  </span>
                  <span className="text-white/55">
                    Selected lists: {taskSyncStatus?.selectedLists.length ?? 0}{' '}
                    • Pending push: {taskSyncStatus?.pendingPushCount ?? 0} •
                    Conflicts: {taskSyncStatus?.conflictCount ?? 0}
                  </span>
                </div>
              </div>
            </div>
          </div>

          {/* Sync Conflicts Card */}
          {conflicts.length > 0 && (
            <div className="rounded-[20px] border border-amber-400/30 bg-[#222834]/90 p-5">
              <div className="flex items-center gap-3">
                <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full border border-amber-400/30 bg-amber-500/15">
                  <AlertTriangle className="h-4.5 w-4.5 text-[#FFDA66]" />
                </div>
                <div>
                  <h3 className="text-[15.5px] font-semibold text-white">
                    Sync Conflicts ({conflicts.length})
                  </h3>
                  <p className="text-[12.5px] text-white/65">
                    Both NEXUS and Google modified these items. Choose which
                    version to keep.
                  </p>
                </div>
              </div>

              <div className="mt-4 flex flex-col gap-3">
                {conflicts.map((conflict) => {
                  let localTitle = conflict.localId;
                  let remoteTitle = conflict.remoteId;
                  let localStatus = '';
                  let remoteStatus = '';
                  try {
                    const l = JSON.parse(conflict.localSnapshotJson);
                    localTitle = l.title || localTitle;
                    localStatus = l.status || '';
                  } catch {
                    // ignore malformed JSON
                  }
                  try {
                    const r = JSON.parse(conflict.remoteSnapshotJson);
                    remoteTitle = r.title || r.summary || remoteTitle;
                    remoteStatus = r.status || (r.deleted ? 'deleted' : '');
                  } catch {
                    // ignore malformed JSON
                  }

                  const busy = resolvingConflictId === conflict.id;

                  return (
                    <div
                      key={conflict.id}
                      className="flex flex-wrap items-center justify-between gap-3 rounded-[14px] border border-white/10 bg-[#141B25]/75 p-3.5"
                    >
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <span className="rounded-full bg-white/10 px-2 py-0.5 text-[10.5px] font-medium uppercase tracking-wider text-white/75">
                            {conflict.entityType}
                          </span>
                          <span className="truncate text-[13.5px] font-medium text-white">
                            {localTitle}
                          </span>
                        </div>
                        <div className="mt-1 flex flex-wrap gap-x-4 gap-y-1 text-[12px] text-white/60">
                          <span>
                            Local: {localTitle}
                            {localStatus ? ` (${localStatus})` : ''}
                          </span>
                          <span>
                            Google: {remoteTitle}
                            {remoteStatus ? ` (${remoteStatus})` : ''}
                          </span>
                        </div>
                      </div>

                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          disabled={busy}
                          onClick={async () => {
                            setResolvingConflictId(conflict.id);
                            try {
                              await nexusApi.resolveSyncConflict(
                                conflict.id,
                                'keep_local'
                              );
                              await Promise.all([
                                loadConflicts(),
                                loadTasksState(status?.connected ?? false),
                                loadCalendarState(status?.connected ?? false),
                                onDataChanged(),
                              ]);
                              onNotify('Conflict resolved: kept NEXUS version');
                            } catch (err) {
                              onNotify(getErrorMessage(err));
                            } finally {
                              setResolvingConflictId(null);
                            }
                          }}
                          className="cursor-pointer rounded-full border border-white/20 bg-white/10 px-3 py-1 text-[12px] font-medium text-white transition-all hover:bg-white/20 disabled:opacity-50"
                        >
                          Keep Local
                        </button>
                        <button
                          type="button"
                          disabled={busy}
                          onClick={async () => {
                            setResolvingConflictId(conflict.id);
                            try {
                              await nexusApi.resolveSyncConflict(
                                conflict.id,
                                'keep_remote'
                              );
                              await Promise.all([
                                loadConflicts(),
                                loadTasksState(status?.connected ?? false),
                                loadCalendarState(status?.connected ?? false),
                                onDataChanged(),
                              ]);
                              onNotify('Conflict resolved: kept Google version');
                            } catch (err) {
                              onNotify(getErrorMessage(err));
                            } finally {
                              setResolvingConflictId(null);
                            }
                          }}
                          className="cursor-pointer rounded-full border border-[#A9BCE1]/35 bg-[#A9BCE1]/15 px-3 py-1 text-[12px] font-medium text-[#E5EEFF] transition-all hover:bg-[#A9BCE1]/25 disabled:opacity-50"
                        >
                          Keep Google
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {/* About Me & AI Context Card (Milestone 3E-1) */}
          <div className="rounded-[20px] border border-white/15 bg-[#222834]/90 p-5">
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div className="flex items-start gap-3">
                <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-white/15 bg-white/[0.08]">
                  <User className="h-5 w-5 text-[#A9BCE1]" />
                </div>
                <div>
                  <h3 className="text-[16px] font-semibold text-white">
                    About Me &amp; AI Context
                  </h3>
                  <p className="mt-1 text-[13px] text-white/65">
                    Personalize how NEXUS addresses you and understands your
                    goals. Stored locally in SQLite; disabling pauses prompt
                    injection without erasing your profile.
                  </p>
                </div>
              </div>

              <button
                type="button"
                onClick={async () => {
                  const next = { ...profile, enabled: !profile.enabled };
                  setProfile(next);
                  try {
                    await nexusApi.saveUserProfile(next);
                    onNotify(
                      next.enabled
                        ? 'AI profile context enabled'
                        : 'AI profile context paused (saved data kept)'
                    );
                  } catch (err) {
                    onNotify(getErrorMessage(err));
                  }
                }}
                className={`cursor-pointer rounded-full border px-3.5 py-1.5 text-[12.5px] font-medium transition-all ${
                  profile.enabled
                    ? 'border-emerald-400/35 bg-emerald-500/20 text-emerald-200 hover:bg-emerald-500/30'
                    : 'border-white/20 bg-white/10 text-white/75 hover:bg-white/20'
                }`}
              >
                {profile.enabled ? 'Context Enabled' : 'Context Disabled'}
              </button>
            </div>

            <div className="mt-4 grid grid-cols-1 gap-3 border-t border-white/10 pt-4 sm:grid-cols-2">
              <label className="flex flex-col gap-1">
                <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                  Name &amp; How to Address Me
                </span>
                <input
                  type="text"
                  value={profile.preferredName}
                  onChange={(e) =>
                    setProfile((p) => ({ ...p, preferredName: e.target.value }))
                  }
                  placeholder="e.g. Alex (call me casually)"
                  className="rounded-[12px] border border-white/15 bg-[#141B25]/80 px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:outline-none"
                />
              </label>

              <label className="flex flex-col gap-1">
                <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                  Preferred Language &amp; Style
                </span>
                <select
                  value={profile.preferredLanguage}
                  onChange={(e) =>
                    setProfile((p) => ({
                      ...p,
                      preferredLanguage: e.target.value,
                    }))
                  }
                  className="cursor-pointer rounded-[12px] border border-white/15 bg-[#141B25]/80 px-3 py-2 text-[13px] text-white focus:outline-none"
                >
                  <option value="Hinglish" className="bg-[#141B25]">
                    Hinglish (Auto-mirror English / Hindi)
                  </option>
                  <option value="English" className="bg-[#141B25]">
                    English
                  </option>
                  <option value="Hindi" className="bg-[#141B25]">
                    Hindi
                  </option>
                </select>
              </label>

              <label className="flex flex-col gap-1">
                <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                  Work / Business Context
                </span>
                <input
                  type="text"
                  value={profile.workContext}
                  onChange={(e) =>
                    setProfile((p) => ({ ...p, workContext: e.target.value }))
                  }
                  placeholder="e.g. CS student & AI automation builder"
                  className="rounded-[12px] border border-white/15 bg-[#141B25]/80 px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:outline-none"
                />
              </label>

              <label className="flex flex-col gap-1">
                <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                  Goals &amp; Priorities
                </span>
                <input
                  type="text"
                  value={profile.goalsPriorities}
                  onChange={(e) =>
                    setProfile((p) => ({
                      ...p,
                      goalsPriorities: e.target.value,
                    }))
                  }
                  placeholder="e.g. Ship NEXUS, finish university labs on time"
                  className="rounded-[12px] border border-white/15 bg-[#141B25]/80 px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:outline-none"
                />
              </label>

              <label className="flex flex-col gap-1">
                <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                  Interests
                </span>
                <input
                  type="text"
                  value={profile.interests}
                  onChange={(e) =>
                    setProfile((p) => ({ ...p, interests: e.target.value }))
                  }
                  placeholder="e.g. Local AI, productivity systems, startups"
                  className="rounded-[12px] border border-white/15 bg-[#141B25]/80 px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:outline-none"
                />
              </label>

              <label className="flex flex-col gap-1">
                <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                  Personal Preferences
                </span>
                <input
                  type="text"
                  value={profile.personalPreferences}
                  onChange={(e) =>
                    setProfile((p) => ({
                      ...p,
                      personalPreferences: e.target.value,
                    }))
                  }
                  placeholder="e.g. Concise replies, direct action steps"
                  className="rounded-[12px] border border-white/15 bg-[#141B25]/80 px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:outline-none"
                />
              </label>

              <label className="flex flex-col gap-1 sm:col-span-2">
                <span className="text-[11px] font-medium uppercase tracking-wider text-white/45">
                  Additional Context for NEXUS
                </span>
                <textarea
                  rows={3}
                  value={profile.additionalContext}
                  onChange={(e) =>
                    setProfile((p) => ({
                      ...p,
                      additionalContext: e.target.value,
                    }))
                  }
                  placeholder="Anything else you want NEXUS to remember about your workflow, schedule preferences, or style..."
                  className="nexus-scroll w-full rounded-[12px] border border-white/15 bg-[#141B25]/80 px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:outline-none"
                />
              </label>
            </div>

            <div className="mt-4 flex flex-wrap items-center justify-between gap-2">
              {!confirmClearProfile ? (
                <button
                  type="button"
                  onClick={() => setConfirmClearProfile(true)}
                  className="cursor-pointer rounded-full border border-white/15 bg-white/[0.06] px-3.5 py-1.5 text-[12px] text-white/70 hover:bg-red-500/20 hover:text-red-200"
                >
                  Clear Profile
                </button>
              ) : (
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={async () => {
                      try {
                        const cleared = await nexusApi.clearUserProfile();
                        setProfile({
                          preferredName: cleared.preferredName,
                          workContext: cleared.workContext,
                          goalsPriorities: cleared.goalsPriorities,
                          interests: cleared.interests,
                          preferredLanguage: cleared.preferredLanguage,
                          personalPreferences: cleared.personalPreferences,
                          additionalContext: cleared.additionalContext,
                          enabled: cleared.enabled,
                        });
                        setConfirmClearProfile(false);
                        onNotify('Profile context cleared');
                      } catch (err) {
                        onNotify(getErrorMessage(err));
                      }
                    }}
                    className="cursor-pointer rounded-full bg-red-500/25 px-3 py-1 text-[12px] font-medium text-red-200 hover:bg-red-500/40"
                  >
                    Confirm Clear
                  </button>
                  <button
                    type="button"
                    onClick={() => setConfirmClearProfile(false)}
                    className="cursor-pointer rounded-full bg-white/10 px-3 py-1 text-[12px] text-white/70"
                  >
                    Cancel
                  </button>
                </div>
              )}

              <button
                type="button"
                disabled={savingProfile}
                onClick={async () => {
                  setSavingProfile(true);
                  try {
                    const saved = await nexusApi.saveUserProfile(profile);
                    setProfile({
                      preferredName: saved.preferredName,
                      workContext: saved.workContext,
                      goalsPriorities: saved.goalsPriorities,
                      interests: saved.interests,
                      preferredLanguage: saved.preferredLanguage,
                      personalPreferences: saved.personalPreferences,
                      additionalContext: saved.additionalContext,
                      enabled: saved.enabled,
                    });
                    onNotify('Saved About Me & AI Context');
                  } catch (err) {
                    onNotify(getErrorMessage(err));
                  } finally {
                    setSavingProfile(false);
                  }
                }}
                className="cursor-pointer rounded-full border border-white/25 bg-white/15 px-4 py-1.5 text-[12.5px] font-medium text-white transition-all hover:bg-white/25 disabled:opacity-50"
              >
                {savingProfile ? 'Saving…' : 'Save Profile'}
              </button>
            </div>
          </div>

          {/* Dedicated Persistent Memory Centre */}
          <AiApiSection onNotify={onNotify} />

          <MemoryCentreSection onNotify={onNotify} />

          {/* Local PC Access Card (Milestone 3E-5) */}
          <div className="rounded-[20px] border border-white/15 bg-[#222834]/90 p-5">
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div className="flex items-start gap-3">
                <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-white/15 bg-white/[0.08]">
                  <FolderOpen className="h-5 w-5 text-[#A9BCE1]" />
                </div>
                <div>
                  <h3 className="text-[16px] font-semibold text-white">
                    Local PC Access
                  </h3>
                  <p className="mt-1 text-[13px] text-white/65">
                    Grant NEXUS AI read/search access only to explicitly approved
                    Windows folders. Any file creation, edit, rename, move, or
                    deletion still requires your approval in the Approval Centre.
                  </p>
                </div>
              </div>

              <button
                type="button"
                disabled={addingLocalFolder}
                onClick={async () => {
                  setAddingLocalFolder(true);
                  try {
                    const picked = await nexusApi.pickLocalFolder();
                    if (!picked) return;
                    const added = await nexusApi.addLocalFolder(picked);
                    setLocalFolders((prev) => [...prev, added]);
                    onNotify(`Approved folder "${added.label}"`);
                  } catch (err) {
                    onNotify(getErrorMessage(err));
                  } finally {
                    setAddingLocalFolder(false);
                  }
                }}
                className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/25 bg-white/15 px-3.5 py-1.5 text-[12.5px] font-medium text-white transition-all hover:bg-white/25 disabled:opacity-50"
              >
                <FolderPlus className="h-3.5 w-3.5" />
                {addingLocalFolder ? 'Selecting…' : 'Add Folder'}
              </button>
            </div>

            <div className="mt-4 space-y-2 border-t border-white/10 pt-4">
              {localFolders.length === 0 ? (
                <div className="rounded-[12px] border border-dashed border-white/15 bg-[#141B25]/50 px-4 py-4 text-[13px] text-white/55">
                  No local folders approved yet. Click &ldquo;Add Folder&rdquo; to
                  authorize a folder such as Documents or a project directory.
                </div>
              ) : (
                localFolders.map((folder) => {
                  const isEditing = editingFolderId === folder.id;
                  const isConfirmingRemove = removingFolderId === folder.id;
                  return (
                    <div
                      key={folder.id}
                      className="flex flex-wrap items-center justify-between gap-3 rounded-[14px] border border-white/10 bg-[#141B25]/70 px-3.5 py-2.5"
                    >
                      <div className="min-w-0 flex-1">
                        {isEditing ? (
                          <div className="flex items-center gap-1.5">
                            <input
                              type="text"
                              value={editingFolderLabel}
                              onChange={(e) =>
                                setEditingFolderLabel(e.target.value)
                              }
                              className="w-56 rounded-[8px] border border-white/20 bg-[#0E131B] px-2.5 py-1 text-[13px] text-white focus:outline-none"
                            />
                            <button
                              type="button"
                              onClick={async () => {
                                try {
                                  const updated =
                                    await nexusApi.updateLocalFolder(
                                      folder.id,
                                      editingFolderLabel
                                    );
                                  setLocalFolders((prev) =>
                                    prev.map((f) =>
                                      f.id === folder.id ? updated : f
                                    )
                                  );
                                  setEditingFolderId(null);
                                  onNotify('Folder label updated');
                                } catch (err) {
                                  onNotify(getErrorMessage(err));
                                }
                              }}
                              className="cursor-pointer rounded-full border border-emerald-400/30 bg-emerald-500/20 p-1 text-emerald-200 hover:bg-emerald-500/30"
                              title="Save label"
                            >
                              <Check className="h-3.5 w-3.5" />
                            </button>
                            <button
                              type="button"
                              onClick={() => setEditingFolderId(null)}
                              className="cursor-pointer rounded-full border border-white/15 bg-white/10 p-1 text-white/70 hover:bg-white/20"
                              title="Cancel"
                            >
                              <X className="h-3.5 w-3.5" />
                            </button>
                          </div>
                        ) : (
                          <div className="flex items-center gap-2">
                            <span className="text-[13.5px] font-medium text-white">
                              {folder.label}
                            </span>
                            <button
                              type="button"
                              onClick={() => {
                                setEditingFolderId(folder.id);
                                setEditingFolderLabel(folder.label);
                              }}
                              className="cursor-pointer rounded p-1 text-white/45 transition hover:bg-white/10 hover:text-white"
                              title="Rename folder label"
                            >
                              <Pencil className="h-3 w-3" />
                            </button>
                          </div>
                        )}
                        <p className="mt-0.5 truncate font-mono text-[11.5px] text-white/50">
                          {folder.path}
                        </p>
                      </div>

                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          onClick={async () => {
                            try {
                              const updated = await nexusApi.updateLocalFolder(
                                folder.id,
                                undefined,
                                !folder.enabled
                              );
                              setLocalFolders((prev) =>
                                prev.map((f) =>
                                  f.id === folder.id ? updated : f
                                )
                              );
                              onNotify(
                                updated.enabled
                                  ? `Enabled access to "${updated.label}"`
                                  : `Paused access to "${updated.label}"`
                              );
                            } catch (err) {
                              onNotify(getErrorMessage(err));
                            }
                          }}
                          className={`cursor-pointer rounded-full border px-3 py-1 text-[12px] font-medium transition-all ${
                            folder.enabled
                              ? 'border-emerald-400/35 bg-emerald-500/20 text-emerald-200 hover:bg-emerald-500/30'
                              : 'border-white/15 bg-white/10 text-white/60 hover:bg-white/20'
                          }`}
                        >
                          {folder.enabled ? 'Enabled' : 'Disabled'}
                        </button>

                        {isConfirmingRemove ? (
                          <div className="flex items-center gap-1">
                            <button
                              type="button"
                              onClick={async () => {
                                try {
                                  await nexusApi.removeLocalFolder(folder.id);
                                  setLocalFolders((prev) =>
                                    prev.filter((f) => f.id !== folder.id)
                                  );
                                  setRemovingFolderId(null);
                                  onNotify(
                                    `Revoked access to "${folder.label}"`
                                  );
                                } catch (err) {
                                  onNotify(getErrorMessage(err));
                                }
                              }}
                              className="cursor-pointer rounded-full border border-rose-400/40 bg-rose-500/25 px-2.5 py-1 text-[11.5px] font-medium text-rose-100 hover:bg-rose-500/35"
                            >
                              Remove
                            </button>
                            <button
                              type="button"
                              onClick={() => setRemovingFolderId(null)}
                              className="cursor-pointer rounded-full border border-white/15 bg-white/10 px-2 py-1 text-[11.5px] text-white/70 hover:bg-white/20"
                            >
                              Cancel
                            </button>
                          </div>
                        ) : (
                          <button
                            type="button"
                            onClick={() => setRemovingFolderId(folder.id)}
                            className="cursor-pointer rounded-full border border-white/15 bg-white/[0.06] p-1.5 text-white/60 transition hover:border-rose-400/35 hover:bg-rose-500/20 hover:text-rose-200"
                            title="Revoke folder access"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })
              )}
            </div>
          </div>

          {/* Data & Storage Management Card (Milestone 3E-4) */}
          <div className="rounded-[20px] border border-white/15 bg-[#222834]/90 p-5">
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div className="flex items-start gap-3">
                <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-white/15 bg-white/[0.08]">
                  <Database className="h-5 w-5 text-[#A9BCE1]" />
                </div>
                <div>
                  <h3 className="text-[16px] font-semibold text-white">
                    Data &amp; Storage
                  </h3>
                  <p className="mt-1 text-[13px] text-white/65">
                    Inspect local SQLite storage, export or back up your NEXUS
                    data, restore from a backup, or safely reset local data
                    without touching Google Cloud or OAuth credentials.
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => void loadStorageStats()}
                className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/15 bg-white/[0.08] px-3 py-1 text-[12px] text-white/80 hover:bg-white/15"
              >
                <RefreshCw className="h-3.5 w-3.5" />
                <span>Refresh</span>
              </button>
            </div>

            {storageError && (
              <div className="mt-4 flex items-center gap-2 rounded-[12px] border border-red-400/30 bg-red-500/15 px-3.5 py-2.5 text-[12.5px] text-red-200">
                <AlertCircle className="h-4 w-4 shrink-0" />
                <span>{storageError}</span>
              </div>
            )}

            {storageStats && (
              <div className="mt-4 grid grid-cols-2 gap-2.5 border-t border-white/10 pt-4 sm:grid-cols-4">
                <div className="rounded-[12px] border border-white/10 bg-[#141B25]/70 p-3">
                  <span className="text-[10.5px] uppercase tracking-wider text-white/45">
                    Database Size
                  </span>
                  <div className="mt-0.5 text-[14px] font-semibold text-white">
                    {(storageStats.dbSizeBytes / 1024).toFixed(1)} KB
                  </div>
                </div>
                <div className="rounded-[12px] border border-white/10 bg-[#141B25]/70 p-3">
                  <span className="text-[10.5px] uppercase tracking-wider text-white/45">
                    Tasks / Events
                  </span>
                  <div className="mt-0.5 text-[14px] font-semibold text-white">
                    {storageStats.tasksCount} / {storageStats.eventsCount}
                  </div>
                </div>
                <div className="rounded-[12px] border border-white/10 bg-[#141B25]/70 p-3">
                  <span className="text-[10.5px] uppercase tracking-wider text-white/45">
                    Projects / Milestones
                  </span>
                  <div className="mt-0.5 text-[14px] font-semibold text-white">
                    {storageStats.projectsCount} /{' '}
                    {storageStats.milestonesCount}
                  </div>
                </div>
                <div className="rounded-[12px] border border-white/10 bg-[#141B25]/70 p-3">
                  <span className="text-[10.5px] uppercase tracking-wider text-white/45">
                    Notes / Indexed Files
                  </span>
                  <div className="mt-0.5 text-[14px] font-semibold text-white">
                    {storageStats.notesCount} / {storageStats.indexedFilesCount}
                  </div>
                </div>
                <div className="rounded-[12px] border border-white/10 bg-[#141B25]/70 p-3 sm:col-span-2">
                  <span className="text-[10.5px] uppercase tracking-wider text-white/45">
                    AI Chat History
                  </span>
                  <div className="mt-0.5 text-[13.5px] font-semibold text-white">
                    {storageStats.conversationsCount} conversations •{' '}
                    {storageStats.messagesCount} messages
                  </div>
                </div>
                <div className="rounded-[12px] border border-white/10 bg-[#141B25]/70 p-3 sm:col-span-2">
                  <span className="text-[10.5px] uppercase tracking-wider text-white/45">
                    Google Integrations
                  </span>
                  <div className="mt-0.5 flex flex-wrap gap-2 text-[12px] text-white/80">
                    <span>
                      Calendar:{' '}
                      {storageStats.googleCalendarConnected ? 'Active' : 'Off'}
                    </span>
                    <span>•</span>
                    <span>
                      Tasks:{' '}
                      {storageStats.googleTasksConnected ? 'Active' : 'Off'}
                    </span>
                    <span>•</span>
                    <span>
                      Drive:{' '}
                      {storageStats.googleDriveConnected ? 'Active' : 'Off'}
                    </span>
                  </div>
                </div>
              </div>
            )}

            {/* Export / Backup / Restore / Clear Chat / Full Reset Buttons */}
            <input
              ref={restoreInputRef}
              type="file"
              accept=".json"
              className="hidden"
              onChange={async (e) => {
                const file = e.target.files?.[0];
                e.target.value = '';
                if (!file) return;
                setStorageError(null);
                try {
                  const rawJson = await file.text();
                  const preview = await nexusApi.validateNexusBackup(rawJson);
                  setRestorePreview({ rawJson, fileName: file.name, preview });
                } catch (err) {
                  setStorageError(getErrorMessage(err));
                }
              }}
            />

            <div className="mt-4 flex flex-wrap items-center gap-2 border-t border-white/10 pt-4">
              <button
                type="button"
                disabled={storageBusy}
                onClick={async () => {
                  setStorageBusy(true);
                  setStorageError(null);
                  try {
                    const path = await nexusApi.exportNexusJsonDialog();
                    if (path) onNotify(`Exported NEXUS JSON to ${path}`);
                  } catch (err) {
                    setStorageError(getErrorMessage(err));
                  } finally {
                    setStorageBusy(false);
                  }
                }}
                className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/20 bg-white/10 px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-white/20 disabled:opacity-50"
              >
                <Download className="h-3.5 w-3.5" />
                <span>Export NEXUS Data</span>
              </button>

              <button
                type="button"
                disabled={storageBusy}
                onClick={async () => {
                  setStorageBusy(true);
                  setStorageError(null);
                  try {
                    const path = await nexusApi.createSqliteBackupDialog();
                    if (path) onNotify(`Created SQLite backup at ${path}`);
                  } catch (err) {
                    setStorageError(getErrorMessage(err));
                  } finally {
                    setStorageBusy(false);
                  }
                }}
                className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/20 bg-white/10 px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-white/20 disabled:opacity-50"
              >
                <HardDrive className="h-3.5 w-3.5" />
                <span>Create Local Backup</span>
              </button>

              <button
                type="button"
                disabled={storageBusy}
                onClick={() => restoreInputRef.current?.click()}
                className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/20 bg-white/10 px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-white/20 disabled:opacity-50"
              >
                <Upload className="h-3.5 w-3.5" />
                <span>Restore from Backup</span>
              </button>

              <button
                type="button"
                disabled={storageBusy}
                onClick={() => setConfirmClearChatOpen(true)}
                className="flex cursor-pointer items-center gap-1.5 rounded-full border border-amber-400/30 bg-amber-500/15 px-3.5 py-1.5 text-[12px] font-medium text-[#FFDA66] hover:bg-amber-500/25 disabled:opacity-50"
              >
                <Trash2 className="h-3.5 w-3.5" />
                <span>Clear AI Chat History</span>
              </button>

              <button
                type="button"
                disabled={storageBusy}
                onClick={() => {
                  setResetInput('');
                  setResetFinalStep(false);
                  setResetModalOpen(true);
                }}
                className="flex cursor-pointer items-center gap-1.5 rounded-full border border-red-400/35 bg-red-500/20 px-3.5 py-1.5 text-[12px] font-medium text-red-200 hover:bg-red-500/35 disabled:opacity-50"
              >
                <AlertTriangle className="h-3.5 w-3.5" />
                <span>Clear All Local NEXUS Data</span>
              </button>
            </div>
          </div>
        </div>
      </section>

      {/* Restore Backup Confirmation Modal */}
      {restorePreview && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-6 backdrop-blur-sm">
          <div className="w-full max-w-lg rounded-[22px] border border-white/20 bg-[#141B25] p-6 shadow-2xl">
            <h3 className="text-[16px] font-semibold text-white">
              Restore from &ldquo;{restorePreview.fileName}&rdquo;?
            </h3>
            <p className="mt-1.5 text-[13px] text-white/70">
              Validated backup (schema v{restorePreview.preview.schemaVersion}):{' '}
              {restorePreview.preview.projects.length} projects,{' '}
              {restorePreview.preview.tasks.length} tasks,{' '}
              {restorePreview.preview.events.length} events,{' '}
              {restorePreview.preview.notes.length} notes,{' '}
              {restorePreview.preview.conversations.length} chats. Restoring
              replaces current local data (OAuth credentials are preserved).
            </p>
            <div className="mt-4 flex flex-wrap items-center justify-between gap-2">
              <button
                type="button"
                onClick={async () => {
                  try {
                    const path = await nexusApi.createSqliteBackupDialog();
                    if (path) onNotify(`Backup saved to ${path}`);
                  } catch (err) {
                    onNotify(getErrorMessage(err));
                  }
                }}
                className="cursor-pointer rounded-full border border-white/20 bg-white/10 px-3.5 py-1.5 text-[12px] text-white hover:bg-white/20"
              >
                Back Up Current First
              </button>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => setRestorePreview(null)}
                  className="cursor-pointer rounded-full bg-white/10 px-3.5 py-1.5 text-[12px] text-white/80"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={storageBusy}
                  onClick={async () => {
                    setStorageBusy(true);
                    try {
                      const summary = await nexusApi.restoreNexusBackup(
                        restorePreview.rawJson
                      );
                      setRestorePreview(null);
                      await Promise.all([
                        loadStorageStats(),
                        loadUserProfile(),
                        onDataChanged(),
                      ]);
                      onNotify(
                        `Restored ${summary.tasksRestored} tasks, ${summary.eventsRestored} events, ${summary.notesRestored} notes`
                      );
                    } catch (err) {
                      setStorageError(getErrorMessage(err));
                    } finally {
                      setStorageBusy(false);
                    }
                  }}
                  className="cursor-pointer rounded-full bg-emerald-500/30 px-4 py-1.5 text-[12px] font-medium text-emerald-100 hover:bg-emerald-500/45 disabled:opacity-50"
                >
                  {storageBusy ? 'Restoring…' : 'Confirm Restore'}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Clear AI Chat History Modal */}
      {confirmClearChatOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-6 backdrop-blur-sm">
          <div className="w-full max-w-md rounded-[22px] border border-white/20 bg-[#141B25] p-6 shadow-2xl">
            <h3 className="text-[16px] font-semibold text-white">
              Clear AI Chat History?
            </h3>
            <p className="mt-2 text-[13px] text-white/75">
              This will permanently delete{' '}
              <strong>{storageStats?.conversationsCount ?? 0}</strong>{' '}
              conversations and{' '}
              <strong>{storageStats?.messagesCount ?? 0}</strong> messages. Your
              About Me profile, tasks, notes, projects, and calendar events will
              NOT be deleted. This cannot be undone unless you have a backup.
            </p>
            <div className="mt-5 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setConfirmClearChatOpen(false)}
                className="cursor-pointer rounded-full bg-white/10 px-4 py-1.5 text-[12px] text-white/80"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={storageBusy}
                onClick={async () => {
                  setStorageBusy(true);
                  try {
                    const [convs, msgs] = await nexusApi.clearAiChatHistory();
                    setConfirmClearChatOpen(false);
                    sessionStorage.removeItem('nexus_ai_composer_draft');
                    await Promise.all([loadStorageStats(), onDataChanged()]);
                    onNotify(
                      `Cleared ${convs} conversations and ${msgs} messages`
                    );
                  } catch (err) {
                    setStorageError(getErrorMessage(err));
                  } finally {
                    setStorageBusy(false);
                  }
                }}
                className="cursor-pointer rounded-full bg-amber-500/25 px-4 py-1.5 text-[12px] font-medium text-[#FFDA66] hover:bg-amber-500/40 disabled:opacity-50"
              >
                {storageBusy ? 'Clearing…' : 'Clear Chat History'}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Full Local Reset Modal */}
      {resetModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-6 backdrop-blur-sm">
          <div className="w-full max-w-lg rounded-[22px] border border-red-400/35 bg-[#141B25] p-6 shadow-2xl">
            <div className="flex items-center gap-2.5 text-red-300">
              <AlertTriangle className="h-5 w-5" />
              <h3 className="text-[16px] font-semibold text-white">
                Reset All Local NEXUS Data
              </h3>
            </div>

            <div className="mt-3 grid grid-cols-1 gap-3 text-[12.5px] sm:grid-cols-2">
              <div className="rounded-[12px] border border-red-400/25 bg-red-500/10 p-3">
                <p className="font-semibold text-red-200">Will Delete Locally</p>
                <ul className="mt-1.5 list-disc space-y-0.5 pl-4 text-white/75">
                  <li>Tasks, Projects &amp; Milestones</li>
                  <li>Notes &amp; Local Calendar Events</li>
                  <li>AI Conversations, Messages &amp; Proposals</li>
                  <li>About Me Profile &amp; Activity Log</li>
                </ul>
              </div>
              <div className="rounded-[12px] border border-emerald-400/25 bg-emerald-500/10 p-3">
                <p className="font-semibold text-emerald-200">Will Preserve</p>
                <ul className="mt-1.5 list-disc space-y-0.5 pl-4 text-white/75">
                  <li>Google Calendar events &amp; Google Tasks</li>
                  <li>Google Drive files &amp; folders</li>
                  <li>Google OAuth tokens &amp; sync settings</li>
                  <li>Schema migrations &amp; Gemini API settings</li>
                </ul>
              </div>
            </div>

            <div className="mt-4">
              <label className="block text-[12px] text-white/75">
                Type <code className="font-bold text-red-300">RESET NEXUS</code>{' '}
                to enable reset:
              </label>
              <input
                type="text"
                value={resetInput}
                onChange={(e) => {
                  setResetInput(e.target.value);
                  setResetFinalStep(false);
                }}
                placeholder="RESET NEXUS"
                className="mt-1.5 w-full rounded-[12px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:outline-none"
              />
            </div>

            <div className="mt-4 flex flex-wrap items-center justify-between gap-2">
              <button
                type="button"
                onClick={async () => {
                  try {
                    const path = await nexusApi.createSqliteBackupDialog();
                    if (path) onNotify(`Backup saved to ${path}`);
                  } catch (err) {
                    onNotify(getErrorMessage(err));
                  }
                }}
                className="cursor-pointer rounded-full border border-white/20 bg-white/10 px-3.5 py-1.5 text-[12px] text-white hover:bg-white/20"
              >
                Create Backup First
              </button>

              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => setResetModalOpen(false)}
                  className="cursor-pointer rounded-full bg-white/10 px-3.5 py-1.5 text-[12px] text-white/80"
                >
                  Cancel
                </button>

                {!resetFinalStep ? (
                  <button
                    type="button"
                    disabled={resetInput.trim() !== 'RESET NEXUS' || storageBusy}
                    onClick={() => setResetFinalStep(true)}
                    className="cursor-pointer rounded-full bg-red-500/30 px-4 py-1.5 text-[12px] font-medium text-red-200 hover:bg-red-500/45 disabled:cursor-default disabled:opacity-40"
                  >
                    Continue to Final Confirmation
                  </button>
                ) : (
                  <button
                    type="button"
                    disabled={storageBusy}
                    onClick={async () => {
                      if (storageBusy) return;
                      setStorageBusy(true);
                      setStorageError(null);
                      try {
                        await nexusApi.resetNexusLocalData(resetInput);
                        sessionStorage.removeItem('nexus_ai_composer_draft');
                        setResetModalOpen(false);
                        await Promise.all([
                          loadStorageStats(),
                          loadUserProfile(),
                          loadConflicts(),
                          onDataChanged(),
                        ]);
                        onNotify('All local NEXUS data has been reset');
                      } catch (err) {
                        setStorageError(getErrorMessage(err));
                      } finally {
                        setStorageBusy(false);
                      }
                    }}
                    className="cursor-pointer rounded-full bg-red-600 px-4 py-1.5 text-[12px] font-semibold text-white hover:bg-red-500 disabled:opacity-50"
                  >
                    {storageBusy ? 'Resetting…' : 'Confirm Full Local Reset'}
                  </button>
                )}
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
