import { useCallback } from 'react';
import { nexusApi } from '../services/api';
import type { CreateTaskInput, Task, UpdateTaskInput } from '../types/models';
import { useAsyncResource } from './useAsyncResource';

export function useTasks() {
  const fetcher = useCallback(() => nexusApi.listTasks(), []);
  const state = useAsyncResource<Task[]>(fetcher, []);

  const createTask = useCallback(
    async (input: CreateTaskInput) => {
      const created = await nexusApi.createTask(input);
      await state.refresh();
      return created;
    },
    [state]
  );

  const updateTask = useCallback(
    async (input: UpdateTaskInput) => {
      const updated = await nexusApi.updateTask(input);
      await state.refresh();
      return updated;
    },
    [state]
  );

  const deleteTask = useCallback(
    async (id: string) => {
      await nexusApi.deleteTask(id);
      await state.refresh();
    },
    [state]
  );

  const toggleTaskStatus = useCallback(
    async (task: Task) => {
      const nextStatus = task.status === 'completed' ? 'pending' : 'completed';
      return updateTask({ id: task.id, status: nextStatus });
    },
    [updateTask]
  );

  return {
    ...state,
    tasks: state.data,
    createTask,
    updateTask,
    deleteTask,
    toggleTaskStatus,
  };
}
