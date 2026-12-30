import type { CalendarEvent, DashboardOverview, Task } from '../types/models';
import { formatDueLabel, formatEventTime } from './dateFormat';
import { getGreetingPeriod, getTimeBasedGreeting } from './greeting';

export interface DeterministicSuggestion {
  id: string;
  title: string;
  detail: string;
  actionLabel: string;
  targetSection: 'tasks' | 'calendar' | 'projects' | 'notes' | 'ai';
  priority: 'high' | 'normal';
}

/**
 * Generates conversational paragraph-style briefing copy directly from SQLite records.
 */
export function buildBriefingParagraphs(
  userName: string,
  overview: DashboardOverview,
  loading: boolean,
  tomorrowEvents: CalendarEvent[] = [],
  tomorrowTasks: Task[] = []
): string[] {
  if (loading) {
    return ['Loading your daily briefing from your local NEXUS workspace…'];
  }

  const period = getGreetingPeriod();
  const pendingCount = overview.pendingTasksCount;
  const deadlinesToday = overview.deadlinesToday;
  const meetingsToday = overview.meetingsToday;
  const topTask = overview.pendingWorks[0];
  const nextEvent = overview.todayEvents[0];
  const activeProjects = overview.projects.filter(
    (p) => p.status !== 'Completed' && !p.archived
  );

  const greeting = getTimeBasedGreeting();

  if (period === 'night') {
    if (tomorrowEvents.length === 0 && tomorrowTasks.length === 0 && overview.pendingWorks.length === 0) {
      return [
        `Good Night, ${userName}! Kal ke liye abhi koi scheduled meeting ya deadline pending nahi hai, isliye subah ka schedule bilkul open hai.`,
        'Aaj raat aaram se rest karo, aur subah fresh start le sakte ho.',
      ];
    }
    const p1Parts: string[] = [];
    if (tomorrowEvents.length > 0) {
      const ev = tomorrowEvents[0];
      p1Parts.push(
        `Good Night, ${userName}! Kal ${formatEventTime(ev.startAt)} ko "${ev.title}" scheduled hai${ev.location ? ` (${ev.location})` : ''}.`
      );
    } else {
      p1Parts.push(
        `Good Night, ${userName}! Kal aapke calendar par koi meeting nahi hai, isliye deep work ke liye achha time milega.`
      );
    }
    if (tomorrowTasks.length > 0) {
      p1Parts.push(
        `Kal "${tomorrowTasks[0].title}" ki deadline hai, toh aaj raat uski preparation ready rakhna helpful rahega.`
      );
    } else if (overview.pendingWorks.length > 0) {
      p1Parts.push(
        `Pending backlog mein "${overview.pendingWorks[0].title}" abhi attention maang raha hai.`
      );
    }
    return [p1Parts.join(' ')];
  }

  if (pendingCount === 0 && meetingsToday === 0) {
    return [
      `${greeting}, ${userName}! Your schedule and task queue are completely clear right now. It is a great window to plan upcoming milestones, capture notes, or start a new project.`,
      activeProjects.length > 0
        ? `You currently have ${activeProjects.length} active ${activeProjects.length === 1 ? 'project' : 'projects'} in progress whenever you are ready to add next steps.`
        : 'Add tasks or events anytime from the sidebar or quick capture bar to populate your daily command centre.',
    ];
  }

  const p1Parts: string[] = [
    `${greeting}, ${userName}! You currently have ${pendingCount} pending ${pendingCount === 1 ? 'task' : 'tasks'}${deadlinesToday > 0 ? ` (${deadlinesToday} due today)` : ''} and ${meetingsToday} scheduled ${meetingsToday === 1 ? 'event' : 'events'} today.`,
  ];

  if (topTask) {
    const dueText = topTask.dueAt ? ` (${formatDueLabel(topTask.dueAt)})` : '';
    p1Parts.push(
      `Your highest-priority item is "${topTask.title}"${dueText}.`
    );
  }

  const p2Parts: string[] = [];
  if (nextEvent) {
    p2Parts.push(
      `Next on your calendar is "${nextEvent.title}" at ${formatEventTime(nextEvent.startAt)}${nextEvent.location ? ` (${nextEvent.location})` : ''}.`
    );
  } else {
    p2Parts.push(
      'Your calendar is open today, giving you an uninterrupted block for deep work.'
    );
  }

  if (activeProjects.length > 0) {
    const leadProject = activeProjects[0];
    p2Parts.push(
      `Across your ${activeProjects.length} active ${activeProjects.length === 1 ? 'project' : 'projects'}, "${leadProject.name}" is at ${leadProject.progress}% completion.`
    );
  }

  return [p1Parts.join(' '), p2Parts.join(' ')];
}

/**
 * Generates actionable suggestions from real pending tasks, deadlines, and today's events.
 */
export function buildActionableSuggestions(
  overview: DashboardOverview
): DeterministicSuggestion[] {
  const suggestions: DeterministicSuggestion[] = [];

  const urgentTask = overview.pendingWorks.find((t) => t.priority === 'high') ?? overview.pendingWorks[0];
  if (urgentTask) {
    suggestions.push({
      id: `sug-task-${urgentTask.id}`,
      title: `Focus on ${urgentTask.title}`,
      detail: `${urgentTask.category} • ${formatDueLabel(urgentTask.dueAt)}`,
      actionLabel: 'Open Tasks',
      targetSection: 'tasks',
      priority: urgentTask.priority === 'high' ? 'high' : 'normal',
    });
  }

  const nextEvent = overview.todayEvents[0];
  if (nextEvent) {
    suggestions.push({
      id: `sug-evt-${nextEvent.id}`,
      title: `Prepare for ${nextEvent.title}`,
      detail: `${formatEventTime(nextEvent.startAt)}${nextEvent.location ? ` • ${nextEvent.location}` : ''}`,
      actionLabel: 'View Calendar',
      targetSection: 'calendar',
      priority: 'normal',
    });
  }

  const activeProject = overview.projects.find(
    (p) => p.status !== 'Completed' && !p.archived
  );
  if (activeProject) {
    suggestions.push({
      id: `sug-proj-${activeProject.id}`,
      title: `Review ${activeProject.name} milestones`,
      detail: `${activeProject.phase} • ${activeProject.completedTasks}/${activeProject.totalTasks} tasks done`,
      actionLabel: 'Open Projects',
      targetSection: 'projects',
      priority: 'normal',
    });
  }

  return suggestions.slice(0, 3);
}
