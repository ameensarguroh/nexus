import { useCallback } from 'react';
import { nexusApi } from '../services/api';
import type { DashboardOverview } from '../types/models';
import { useAsyncResource } from './useAsyncResource';

const EMPTY_OVERVIEW: DashboardOverview = {
  deadlinesToday: 0,
  pendingTasksCount: 0,
  meetingsToday: 0,
  pendingWorks: [],
  todayEvents: [],
  recentActivity: [],
  tasks: [],
  projects: [],
};

export function useDashboardData() {
  const fetcher = useCallback(() => nexusApi.getDashboardOverview(), []);
  return useAsyncResource(fetcher, EMPTY_OVERVIEW);
}
