import { useCallback } from 'react';
import { nexusApi } from '../services/api';
import type {
  CalendarEvent,
  CreateEventInput,
  UpdateEventInput,
} from '../types/models';
import { useAsyncResource } from './useAsyncResource';

export function useEvents() {
  const fetcher = useCallback(() => nexusApi.listEvents(), []);
  const state = useAsyncResource<CalendarEvent[]>(fetcher, []);

  const createEvent = useCallback(
    async (input: CreateEventInput) => {
      const created = await nexusApi.createEvent(input);
      await state.refresh();
      return created;
    },
    [state]
  );

  const updateEvent = useCallback(
    async (input: UpdateEventInput) => {
      const updated = await nexusApi.updateEvent(input);
      await state.refresh();
      return updated;
    },
    [state]
  );

  const deleteEvent = useCallback(
    async (id: string) => {
      await nexusApi.deleteEvent(id);
      await state.refresh();
    },
    [state]
  );

  return {
    ...state,
    events: state.data,
    createEvent,
    updateEvent,
    deleteEvent,
  };
}
