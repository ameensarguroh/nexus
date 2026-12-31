export type NavSectionId =
  | 'dashboard'
  | 'ai-assistant'
  | 'tasks'
  | 'calendar'
  | 'notes'
  | 'university'
  | 'projects'
  | 'finance'
  | 'business'
  | 'drive'
  | 'network'
  | 'trash'
  | 'settings';

export interface NavItem {
  id: NavSectionId;
  label: string;
  group: 'main' | 'management' | 'locations';
}

export interface SuggestionItem {
  id: string;
  title: string;
  detail: string;
  actionLabel: string;
  priority: 'high' | 'normal';
}

export interface PendingWorkItem {
  id: string;
  title: string;
  source: string;
  dueLabel: string;
  urgent?: boolean;
}

export interface ScheduleEvent {
  id: string;
  time: string;
  title: string;
  context: string;
  status: 'upcoming' | 'next' | 'later';
}

export interface ActivityEntry {
  id: string;
  action: string;
  target: string;
  timeAgo: string;
}

export interface TaskTile {
  id: string;
  title: string;
  tag: string;
  due: string;
  status: 'completed' | 'pending';
}

export interface ProjectTile {
  id: string;
  name: string;
  phase: string;
  progress: number;
  status: 'completed' | 'pending';
}

export interface WeatherSummary {
  temperatureC: number;
  location: string;
}

export interface DashboardSampleData {
  userName: string;
  fullName: string;
  summaryCounts: {
    deadlines: number;
    keyTasks: number;
    meetings: number;
  };
  weather: WeatherSummary;
  briefingParagraphs: string[];
  suggestions: SuggestionItem[];
  pendingWorksCount: number;
  pendingWorks: PendingWorkItem[];
  schedule: ScheduleEvent[];
  activityLog: ActivityEntry[];
  tasks: TaskTile[];
  projects: ProjectTile[];
}
