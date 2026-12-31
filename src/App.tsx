import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { MotionConfig } from 'motion/react';
import wallpaperUrl from '../assets/wallpapers/wallpaper-1.jpg';
import { DEFAULT_PROFILE, SIDEBAR_NAV_ITEMS } from './data/navigation';
import { useDashboardData } from './hooks/useDashboardData';
import { getErrorMessage, isTauriRuntime, nexusApi } from './services/api';
import type { NavSectionId } from './types/dashboard';
import type { CalendarEvent, DashboardBriefing, FinanceOverview, Task } from './types/models';
import {
  buildActionableSuggestions,
  buildBriefingParagraphs,
} from './utils/dashboardInsights';
import {
  getGreetingPeriod,
  getLocalDateKey,
  getTomorrowDateKey,
} from './utils/greeting';
import { UtilityStrip } from './components/layout/UtilityStrip';
import { Sidebar } from './components/layout/Sidebar';
import { GreetingHeader } from './components/dashboard/GreetingHeader';
import { BriefingCard } from './components/dashboard/BriefingCard';
import { SuggestionsCard } from './components/dashboard/SuggestionsCard';
import { PendingWorksCard } from './components/dashboard/PendingWorksCard';
import { ScheduleCard } from './components/dashboard/ScheduleCard';
import { ActivityLogCard } from './components/dashboard/ActivityLogCard';
import { TasksCard } from './components/dashboard/TasksCard';
import { ProjectsCard } from './components/dashboard/ProjectsCard';
import { ProjectsView } from './components/projects/ProjectsView';
import { TasksView } from './components/tasks/TasksView';
import { NotesView } from './components/notes/NotesView';
import { CalendarView } from './components/calendar/CalendarView';
import { AiAssistantView } from './components/ai/AiAssistantView';
import { DriveView } from './components/drive/DriveView';
import { FinanceView } from './components/finance/FinanceView';
import { SettingsView } from './components/settings/SettingsView';
import { MessageComposer } from './components/ai/MessageComposer';
import type { QuickCaptureDraft } from './utils/quickCapture';

export function App() {
  const [activeSection, setActiveSection] = useState<NavSectionId>('dashboard');
  const [notice, setNotice] = useState<string | null>(null);
  const [captureVersion, setCaptureVersion] = useState(0);
  const [pendingAiPrompt, setPendingAiPrompt] = useState<string | null>(null);
  const [financeSnapshot, setFinanceSnapshot] = useState<FinanceOverview | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    const loadFin = async () => {
      try {
        const fin = await nexusApi.getFinanceOverview();
        if (active) setFinanceSnapshot(fin);
      } catch {
        // ignore
      }
    };
    void loadFin();
    return () => {
      active = false;
    };
  }, [activeSection, captureVersion]);

  const {
    data: overview,
    loading: dashboardLoading,
    error: dashboardError,
    refresh: refreshDashboard,
  } = useDashboardData();

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    void listen('nexus-data-changed', () => {
      void refreshDashboard();
      setCaptureVersion((v) => v + 1);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, [refreshDashboard]);

  const showNotice = (text: string) => {
    setNotice(text);
    window.setTimeout(() => {
      setNotice((current) => (current === text ? null : current));
    }, 3200);
  };

  const handleWorkspaceDataChanged = useCallback(async () => {
    setCaptureVersion((v) => v + 1);
    await refreshDashboard();
  }, [refreshDashboard]);

  const handleSelectSection = (section: NavSectionId) => {
    setActiveSection(section);
    if (section === 'dashboard') {
      void refreshDashboard();
    }
  };

  const handleToggleTask = async (task: Task) => {
    try {
      const nextStatus = task.status === 'completed' ? 'pending' : 'completed';
      await nexusApi.updateTask({ id: task.id, status: nextStatus });
      await refreshDashboard();
      showNotice(
        nextStatus === 'completed'
          ? `Completed "${task.title}"`
          : `Reopened "${task.title}"`
      );
    } catch (err) {
      showNotice(getErrorMessage(err));
    }
  };

  const handleSaveQuickCapture = async (draft: QuickCaptureDraft) => {
    if (draft.kind === 'task') {
      const dueAt = draft.date
        ? draft.startTime
          ? new Date(`${draft.date}T${draft.startTime}:00`).toISOString()
          : draft.date
        : null;
      await nexusApi.createTask({
        title: draft.title.trim(),
        description: draft.description.trim(),
        dueAt,
        priority: draft.priority,
        category: 'Personal',
      });
      showNotice(`Saved task "${draft.title.trim()}"`);
    } else if (draft.kind === 'note') {
      await nexusApi.createNote({
        title: draft.title.trim(),
        content: draft.description.trim() || draft.title.trim(),
        folder: 'General',
      });
      showNotice(`Saved note "${draft.title.trim()}"`);
    } else {
      const startAt =
        draft.allDay || !draft.startTime
          ? draft.date!
          : `${draft.date}T${draft.startTime}:00`;
      const endAt =
        !draft.allDay && draft.endTime && draft.date
          ? `${draft.date}T${draft.endTime}:00`
          : null;
      await nexusApi.createEvent({
        title: draft.title.trim(),
        description: draft.description.trim(),
        startAt,
        endAt,
        location: draft.location.trim(),
        eventType: 'meeting',
      });
      showNotice(`Scheduled "${draft.title.trim()}"`);
    }

    setCaptureVersion((v) => v + 1);
    await refreshDashboard();
  };

  const [aiBriefing, setAiBriefing] = useState<DashboardBriefing | null>(null);
  const [allTasks, setAllTasks] = useState<Task[]>([]);
  const [allEvents, setAllEvents] = useState<CalendarEvent[]>([]);
  const lastFetchedSignatureRef = useRef<string>('');
  const briefingInFlightRef = useRef<boolean>(false);

  useEffect(() => {
    let active = true;
    void Promise.all([nexusApi.listTasks(), nexusApi.listEvents()])
      .then(([t, e]) => {
        if (!active) return;
        setAllTasks(t);
        setAllEvents(e);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [overview, captureVersion]);

  const tomorrowKey = useMemo(() => getTomorrowDateKey(), [overview]);
  const tomorrowEvents = useMemo(
    () =>
      allEvents.filter((ev) => {
        const s = ev.startAt.trim();
        if (/^\d{4}-\d{2}-\d{2}$/.test(s)) return s === tomorrowKey;
        const d = new Date(s);
        if (Number.isNaN(d.getTime())) return s.slice(0, 10) === tomorrowKey;
        return getLocalDateKey(d) === tomorrowKey;
      }),
    [allEvents, tomorrowKey]
  );
  const tomorrowTasks = useMemo(
    () =>
      allTasks.filter((t) => {
        if (t.status === 'completed' || !t.dueAt) return false;
        const s = t.dueAt.trim();
        if (/^\d{4}-\d{2}-\d{2}$/.test(s)) return s === tomorrowKey;
        const d = new Date(s);
        if (Number.isNaN(d.getTime())) return s.slice(0, 10) === tomorrowKey;
        return getLocalDateKey(d) === tomorrowKey;
      }),
    [allTasks, tomorrowKey]
  );

  const overviewSignature = useMemo(() => {
    const dateKey = getLocalDateKey();
    const period = getGreetingPeriod();
    return `${dateKey}|${period}|${overview.pendingTasksCount}|${overview.deadlinesToday}|${overview.meetingsToday}|${overview.pendingWorks.map((t) => `${t.id}:${t.updatedAt}`).join(',')}|${overview.projects.map((p) => `${p.id}:${p.progress}`).join(',')}|${overview.todayEvents.map((e) => e.id).join(',')}`;
  }, [overview]);

  useEffect(() => {
    if (dashboardLoading || activeSection !== 'dashboard') return;
    if (lastFetchedSignatureRef.current === overviewSignature) return;
    if (briefingInFlightRef.current) return;

    const timer = window.setTimeout(async () => {
      if (briefingInFlightRef.current) return;
      briefingInFlightRef.current = true;
      try {
        const res = await nexusApi.getDashboardBriefing(false);
        setAiBriefing(res);
        lastFetchedSignatureRef.current = overviewSignature;
      } catch {
        // Keep last valid briefing or deterministic fallback gracefully
      } finally {
        briefingInFlightRef.current = false;
      }
    }, 650);

    return () => window.clearTimeout(timer);
  }, [activeSection, dashboardLoading, overviewSignature]);

  const briefingParagraphs = useMemo(() => {
    const base =
      aiBriefing && aiBriefing.paragraphs.length > 0 && !dashboardLoading
        ? aiBriefing.paragraphs
        : buildBriefingParagraphs(
            DEFAULT_PROFILE.userName,
            overview,
            dashboardLoading,
            tomorrowEvents,
            tomorrowTasks
          );
    if (financeSnapshot?.briefing.hasData) {
      const fin = financeSnapshot.briefing;
      const finLine = [
        ...fin.summaryLines,
        fin.hasShortage ? `${fin.statusMessage} ${fin.priorityAction}` : fin.priorityAction,
      ].join(' ');
      return [...base, `Finance: ${finLine}`];
    }
    return base;
  }, [aiBriefing, overview, dashboardLoading, tomorrowEvents, tomorrowTasks, financeSnapshot]);

  const suggestions = useMemo(
    () =>
      aiBriefing && aiBriefing.suggestions.length > 0 && !dashboardLoading
        ? aiBriefing.suggestions
        : buildActionableSuggestions(overview),
    [aiBriefing, overview, dashboardLoading]
  );

  const activeNavItem = SIDEBAR_NAV_ITEMS.find((i) => i.id === activeSection);

  return (
    <MotionConfig reducedMotion="user">
      <div className="relative flex h-screen w-screen flex-col overflow-hidden bg-[#0c1118]">
        {/* Wallpaper Background Layer */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 z-0 bg-cover bg-center bg-no-repeat"
          style={{ backgroundImage: `url(${wallpaperUrl})` }}
        />

        {/* Top Utility Strip (45px) */}
        <UtilityStrip onNavigateSection={handleSelectSection} />

        {/* Main Workspace */}
        <div className="relative z-10 flex min-h-0 flex-1 gap-[23px] px-[20px] pt-[23px] pb-[20px]">
          {/* Left Column: Extended Sidebar */}
          <div className="flex h-full min-h-0 w-[240px] shrink-0 flex-col">
            <Sidebar
              items={SIDEBAR_NAV_ITEMS}
              activeId={activeSection}
              fullName={DEFAULT_PROFILE.fullName}
              onSelect={handleSelectSection}
            />
          </div>

          {/* Right Column: Dashboard Content + Bottom AI Bar */}
          <main className="flex h-full min-h-0 min-w-0 flex-1 flex-col">
            {activeSection === 'dashboard' ? (
              <div className="flex min-h-0 flex-1 flex-col">
                {/* Greeting & Weather Row */}
                <div className="pt-[3px] pb-[23px]">
                  <GreetingHeader
                    userName={DEFAULT_PROFILE.userName}
                    summaryCounts={{
                      deadlines: overview.deadlinesToday,
                      keyTasks: overview.pendingTasksCount,
                      meetings: overview.meetingsToday,
                    }}
                    tomorrowCounts={{
                      deadlines: tomorrowTasks.length,
                      keyTasks: tomorrowTasks.length,
                      meetings: tomorrowEvents.length,
                    }}
                    weather={DEFAULT_PROFILE.weather}
                  />
                </div>

                {/* 3-Row Dashboard Grid */}
                <div className="grid min-h-0 flex-1 grid-rows-3 gap-[10px]">
                  {/* Row 1: Briefing & Suggestions */}
                  <div className="grid min-h-0 grid-cols-2 gap-[10px]">
                    <BriefingCard paragraphs={briefingParagraphs} />
                    <SuggestionsCard
                      items={suggestions}
                      loading={dashboardLoading}
                      onAction={(item) =>
                        handleSelectSection(
                          item.targetSection === 'ai'
                            ? 'ai-assistant'
                            : item.targetSection
                        )
                      }
                    />
                  </div>

                  {/* Row 2: Pending Works, Today's Schedule, Activity Log */}
                  <div className="grid min-h-0 grid-cols-3 gap-[10px]">
                    <PendingWorksCard
                      totalCount={overview.pendingTasksCount}
                      items={overview.pendingWorks}
                      loading={dashboardLoading}
                      onSelectTask={() => handleSelectSection('tasks')}
                    />
                    <ScheduleCard
                      items={overview.todayEvents}
                      loading={dashboardLoading}
                      onViewComplete={() => handleSelectSection('calendar')}
                    />
                    <ActivityLogCard
                      items={overview.recentActivity}
                      loading={dashboardLoading}
                      onViewAll={() => handleSelectSection('tasks')}
                    />
                  </div>

                  {/* Row 3: Your Tasks & Projects */}
                  <div className="grid min-h-0 grid-cols-2 gap-[10px]">
                    <TasksCard
                      tasks={overview.tasks}
                      loading={dashboardLoading}
                      onToggleTask={handleToggleTask}
                      onViewAll={() => handleSelectSection('tasks')}
                    />
                    <ProjectsCard
                      projects={overview.projects}
                      loading={dashboardLoading}
                      onViewAll={() => handleSelectSection('projects')}
                    />
                  </div>
                </div>
              </div>
            ) : activeSection === 'projects' ? (
              <ProjectsView
                onDataChanged={handleWorkspaceDataChanged}
                onOpenTasks={() => handleSelectSection('tasks')}
                onNotify={showNotice}
              />
            ) : activeSection === 'tasks' ? (
              <TasksView
                key={`tasks-${captureVersion}`}
                onDataChanged={handleWorkspaceDataChanged}
                onNotify={showNotice}
              />
            ) : activeSection === 'notes' ? (
              <NotesView
                key={`notes-${captureVersion}`}
                onDataChanged={handleWorkspaceDataChanged}
                onNotify={showNotice}
              />
            ) : activeSection === 'calendar' ? (
              <CalendarView
                key={`calendar-${captureVersion}`}
                onDataChanged={handleWorkspaceDataChanged}
                onNotify={showNotice}
              />
            ) : activeSection === 'ai-assistant' ? (
              <AiAssistantView
                pendingPrompt={pendingAiPrompt}
                onPendingPromptConsumed={() => setPendingAiPrompt(null)}
                onDataChanged={handleWorkspaceDataChanged}
                onNotify={showNotice}
              />
            ) : activeSection === 'finance' ? (
              <FinanceView
                refreshKey={captureVersion}
                onAskAi={(prompt) => {
                  setPendingAiPrompt(prompt);
                  setActiveSection('ai-assistant');
                }}
                onNotify={showNotice}
              />
            ) : activeSection === 'drive' ? (
              <DriveView
                onNavigateSettings={() => handleSelectSection('settings')}
                onNotify={showNotice}
              />
            ) : activeSection === 'settings' ? (
              <SettingsView
                onDataChanged={handleWorkspaceDataChanged}
                onNotify={showNotice}
              />
            ) : (
              <div
                className="flex min-h-0 flex-1 flex-col items-center justify-center rounded-[25px] p-8 text-center"
                style={{
                  background: 'var(--bg-card)',
                  border: 'var(--border-card)',
                  backdropFilter: 'blur(var(--blur-card))',
                  WebkitBackdropFilter: 'blur(var(--blur-card))',
                }}
              >
                <h2 className="text-[22px] font-semibold text-white">
                  {activeNavItem?.label ?? 'Section'}
                </h2>
                <p className="mt-2 max-w-md text-[14px] text-white/65">
                  This module view will be built in the upcoming Phase 2
                  milestones (2C–2F). Your SQLite data is already connected on
                  the Dashboard.
                </p>
                <button
                  type="button"
                  onClick={() => handleSelectSection('dashboard')}
                  className="mt-5 cursor-pointer rounded-full border border-white/20 bg-white/10 px-4 py-1.5 text-[13px] font-medium text-white transition-all duration-150 hover:bg-white/20 active:scale-[0.97] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45"
                >
                  Back to Dashboard
                </button>
              </div>
            )}

            {/* Bottom AI Message & Utility Bar (hidden inside full-page AI Assistant) */}
            {activeSection !== 'ai-assistant' && (
              <div className="mt-[12px] shrink-0">
                <MessageComposer
                  onSaveDraft={handleSaveQuickCapture}
                  onAskNexus={(prompt) => {
                    setPendingAiPrompt(prompt);
                    setActiveSection('ai-assistant');
                  }}
                />
              </div>
            )}
          </main>
        </div>

        {/* Subtle Error or Feedback Toast */}
        {(notice || dashboardError) && (
          <div
            role="status"
            className="pointer-events-none fixed top-[56px] right-[24px] z-40 rounded-full border border-white/15 bg-black/80 px-4 py-1.5 text-[12px] font-medium text-white/90 shadow-lg backdrop-blur-md"
          >
            {notice ?? dashboardError}
          </div>
        )}
      </div>
    </MotionConfig>
  );
}

export default App;
