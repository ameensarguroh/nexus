import { useCallback } from 'react';
import { nexusApi } from '../services/api';
import type { CreateNoteInput, Note, UpdateNoteInput } from '../types/models';
import { useAsyncResource } from './useAsyncResource';

export function useNotes() {
  const fetcher = useCallback(() => nexusApi.listNotes(), []);
  const state = useAsyncResource<Note[]>(fetcher, []);

  const createNote = useCallback(
    async (input: CreateNoteInput) => {
      const created = await nexusApi.createNote(input);
      await state.refresh();
      return created;
    },
    [state]
  );

  const updateNote = useCallback(
    async (input: UpdateNoteInput) => {
      const updated = await nexusApi.updateNote(input);
      await state.refresh();
      return updated;
    },
    [state]
  );

  const deleteNote = useCallback(
    async (id: string) => {
      await nexusApi.deleteNote(id);
      await state.refresh();
    },
    [state]
  );

  return {
    ...state,
    notes: state.data,
    createNote,
    updateNote,
    deleteNote,
  };
}
