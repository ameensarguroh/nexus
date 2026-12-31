import type { NavItem } from '../types/dashboard';

export const SIDEBAR_NAV_ITEMS: NavItem[] = [
  { id: 'dashboard', label: 'Dashboard', group: 'main' },
  { id: 'ai-assistant', label: 'AI Assistant', group: 'main' },
  { id: 'tasks', label: 'Tasks', group: 'main' },
  { id: 'calendar', label: 'Calendar', group: 'main' },
  { id: 'notes', label: 'Notes', group: 'main' },
  { id: 'university', label: 'University', group: 'management' },
  { id: 'projects', label: 'Projects', group: 'management' },
  { id: 'finance', label: 'Finance', group: 'management' },
  { id: 'business', label: 'Business', group: 'management' },
  { id: 'drive', label: 'Drive', group: 'locations' },
  { id: 'network', label: 'Network', group: 'locations' },
  { id: 'trash', label: 'Trash', group: 'locations' },
];

export const DEFAULT_PROFILE = {
  userName: 'Alex',
  fullName: 'Nexus User',
  weather: {
    temperatureC: 28,
    location: 'Dubai,\nUnited Arab Emirates',
  },
};
