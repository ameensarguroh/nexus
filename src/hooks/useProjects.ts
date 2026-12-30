import { useCallback } from 'react';
import { nexusApi } from '../services/api';
import type {
  CreateMilestoneInput,
  CreateProjectInput,
  Project,
  UpdateMilestoneInput,
  UpdateProjectInput,
} from '../types/models';
import { useAsyncResource } from './useAsyncResource';

export function useProjects() {
  const fetcher = useCallback(() => nexusApi.listProjects(), []);
  const state = useAsyncResource<Project[]>(fetcher, []);

  const createProject = useCallback(
    async (input: CreateProjectInput) => {
      const created = await nexusApi.createProject(input);
      await state.refresh();
      return created;
    },
    [state]
  );

  const updateProject = useCallback(
    async (input: UpdateProjectInput) => {
      const updated = await nexusApi.updateProject(input);
      await state.refresh();
      return updated;
    },
    [state]
  );

  const deleteProject = useCallback(
    async (id: string) => {
      await nexusApi.deleteProject(id);
      await state.refresh();
    },
    [state]
  );

  const listMilestones = useCallback(
    (projectId?: string) => nexusApi.listMilestones(projectId),
    []
  );

  const createMilestone = useCallback(
    (input: CreateMilestoneInput) => nexusApi.createMilestone(input),
    []
  );

  const updateMilestone = useCallback(
    (input: UpdateMilestoneInput) => nexusApi.updateMilestone(input),
    []
  );

  const deleteMilestone = useCallback(
    (id: string) => nexusApi.deleteMilestone(id),
    []
  );

  const reorderMilestones = useCallback(
    (projectId: string, orderedIds: string[]) =>
      nexusApi.reorderMilestones(projectId, orderedIds),
    []
  );

  return {
    ...state,
    projects: state.data,
    createProject,
    updateProject,
    deleteProject,
    listMilestones,
    createMilestone,
    updateMilestone,
    deleteMilestone,
    reorderMilestones,
  };
}
