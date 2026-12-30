import { useEffect, useMemo, useState } from 'react';
import {
  Folder,
  FolderKanban,
  NotebookPen,
  Pin,
  PinOff,
  Plus,
  Save,
  Search,
  Trash2,
} from 'lucide-react';
import { useNotes } from '../../hooks/useNotes';
import { useProjects } from '../../hooks/useProjects';
import { getErrorMessage } from '../../services/api';
import type { Note } from '../../types/models';
import { formatRelativeTime } from '../../utils/dateFormat';

interface NotesViewProps {
  onDataChanged: () => Promise<void>;
  onNotify: (msg: string) => void;
}

const DEFAULT_FOLDERS = ['General', 'NEXUS', 'University', 'Business', 'Personal'];

export function NotesView({ onDataChanged, onNotify }: NotesViewProps) {
  const { notes, loading, error, createNote, updateNote, deleteNote } =
    useNotes();
  const { projects } = useProjects();

  const [folderFilter, setFolderFilter] = useState<string>('All');
  const [search, setSearch] = useState('');
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  // Editor state
  const [draftTitle, setDraftTitle] = useState('');
  const [draftContent, setDraftContent] = useState('');
  const [draftFolder, setDraftFolder] = useState('General');
  const [draftProjectId, setDraftProjectId] = useState('');
  const [saving, setSaving] = useState(false);

  const projectMap = useMemo(() => {
    const map = new Map<string, string>();
    for (const p of projects) {
      map.set(p.id, p.name);
    }
    return map;
  }, [projects]);

  const folders = useMemo(() => {
    const set = new Set<string>(['All']);
    for (const n of notes) {
      if (n.folder) set.add(n.folder);
    }
    return Array.from(set);
  }, [notes]);

  const folderOptions = useMemo(() => {
    const set = new Set<string>(DEFAULT_FOLDERS);
    for (const n of notes) {
      if (n.folder) set.add(n.folder);
    }
    return Array.from(set);
  }, [notes]);

  const filteredNotes = useMemo(() => {
    const q = search.trim().toLowerCase();
    return notes.filter((n) => {
      if (folderFilter !== 'All' && n.folder !== folderFilter) return false;
      if (q) {
        return (
          n.title.toLowerCase().includes(q) ||
          n.content.toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [notes, folderFilter, search]);

  const selectedNote: Note | null = useMemo(
    () =>
      filteredNotes.find((n) => n.id === selectedId) ??
      filteredNotes[0] ??
      null,
    [filteredNotes, selectedId]
  );

  useEffect(() => {
    if (selectedNote) {
      setDraftTitle(selectedNote.title);
      setDraftContent(selectedNote.content);
      setDraftFolder(selectedNote.folder);
      setDraftProjectId(selectedNote.projectId ?? '');
      setConfirmDeleteId(null);
    } else {
      setDraftTitle('');
      setDraftContent('');
      setDraftFolder('General');
      setDraftProjectId('');
    }
  }, [selectedNote?.id, selectedNote?.updatedAt]);

  const hasUnsavedChanges = Boolean(
    selectedNote &&
      (draftTitle !== selectedNote.title ||
        draftContent !== selectedNote.content ||
        draftFolder !== selectedNote.folder ||
        draftProjectId !== (selectedNote.projectId ?? ''))
  );

  const handleCreateNote = async () => {
    try {
      const targetFolder = folderFilter === 'All' ? 'General' : folderFilter;
      const created = await createNote({
        title: 'Untitled Note',
        content: '',
        folder: targetFolder,
        pinned: false,
      });
      setSelectedId(created.id);
      await onDataChanged();
      onNotify('Created new note');
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleSave = async () => {
    if (!selectedNote) return;
    const trimmedTitle = draftTitle.trim();
    if (!trimmedTitle) {
      onNotify('Note title cannot be empty');
      return;
    }

    setSaving(true);
    try {
      await updateNote({
        id: selectedNote.id,
        title: trimmedTitle,
        content: draftContent,
        folder: draftFolder.trim() || 'General',
        projectId: draftProjectId || null,
      });
      await onDataChanged();
      onNotify(`Saved "${trimmedTitle}"`);
    } catch (err) {
      onNotify(getErrorMessage(err));
    } finally {
      setSaving(false);
    }
  };

  const handleTogglePin = async (note: Note) => {
    try {
      await updateNote({ id: note.id, pinned: !note.pinned });
      await onDataChanged();
      onNotify(note.pinned ? `Unpinned "${note.title}"` : `Pinned "${note.title}"`);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleDelete = async (note: Note) => {
    try {
      await deleteNote(note.id);
      setConfirmDeleteId(null);
      setSelectedId(null);
      await onDataChanged();
      onNotify(`Deleted "${note.title}"`);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const activeProjects = projects.filter((p) => !p.archived);

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-[10px]">
      {/* Top Toolbar */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-3 rounded-[25px] px-[18px] py-[10px]"
        style={{
          background: 'var(--bg-card)',
          border: 'var(--border-card)',
          backdropFilter: 'blur(var(--blur-card))',
          WebkitBackdropFilter: 'blur(var(--blur-card))',
        }}
      >
        <div className="flex flex-wrap items-center gap-1.5">
          {folders.map((folder) => {
            const active = folderFilter === folder;
            return (
              <button
                key={folder}
                type="button"
                onClick={() => setFolderFilter(folder)}
                className={`cursor-pointer rounded-full px-3 py-1 text-[12px] font-medium transition-all duration-150 active:scale-[0.97] ${
                  active
                    ? 'text-white'
                    : 'text-white/60 hover:bg-white/[0.08] hover:text-white'
                }`}
                style={
                  active
                    ? {
                        background: 'var(--bg-pill-glass)',
                        boxShadow: 'var(--shadow-pill-glass)',
                      }
                    : undefined
                }
              >
                {folder}
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-2">
          <div className="flex items-center gap-1.5 rounded-full border border-white/15 bg-[#222834] px-3 py-1">
            <Search className="h-3.5 w-3.5 text-white/45" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search notes…"
              className="w-[150px] bg-transparent text-[12px] text-white placeholder:text-white/40 focus:outline-none"
            />
          </div>

          <button
            type="button"
            onClick={handleCreateNote}
            className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/25 bg-white/15 px-3.5 py-1 text-[12px] font-medium text-white transition-all duration-150 hover:bg-white/25 active:scale-[0.97]"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>New Note</span>
          </button>
        </div>
      </div>

      {/* Main Split: Notes List + Note Editor */}
      <div className="grid min-h-0 flex-1 grid-cols-12 gap-[10px]">
        {/* Notes List */}
        <section
          className="col-span-4 flex min-h-0 flex-col overflow-hidden rounded-[25px]"
          style={{
            background: 'var(--bg-card)',
            border: 'var(--border-card)',
            backdropFilter: 'blur(var(--blur-card))',
            WebkitBackdropFilter: 'blur(var(--blur-card))',
          }}
        >
          <div
            className="flex h-[38px] shrink-0 items-center justify-between px-[15px]"
            style={{ background: 'var(--bg-card-header)' }}
          >
            <span className="text-[14px] font-medium text-white">Notes</span>
            <span className="text-[12px] text-white/55 tabular-nums">
              {filteredNotes.length}
            </span>
          </div>

          <div className="nexus-scroll flex flex-1 flex-col gap-[6px] overflow-y-auto p-[10px]">
            {loading ? (
              <div className="flex flex-1 items-center justify-center text-[13px] text-white/50">
                Loading notes…
              </div>
            ) : error ? (
              <div className="flex flex-1 items-center justify-center px-4 text-center text-[13px] text-red-300">
                {error}
              </div>
            ) : filteredNotes.length === 0 ? (
              <div className="flex flex-1 flex-col items-center justify-center gap-2 text-center text-[13px] text-white/55">
                <NotebookPen className="h-7 w-7 text-white/30" />
                <span>No notes found.</span>
              </div>
            ) : (
              filteredNotes.map((note) => {
                const isSelected = selectedNote?.id === note.id;
                const linkedProjectName = note.projectId
                  ? projectMap.get(note.projectId)
                  : null;

                return (
                  <button
                    key={note.id}
                    type="button"
                    onClick={() => setSelectedId(note.id)}
                    className={`flex w-full cursor-pointer flex-col gap-1.5 rounded-[16px] border px-[13px] py-[10px] text-left transition-all duration-150 active:scale-[0.99] ${
                      isSelected
                        ? 'border-white/45 bg-[#2a3242]'
                        : 'border-white/15 bg-[#222834] hover:border-white/30 hover:bg-[#272f3d]'
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate text-[13px] font-medium text-white">
                        {note.title}
                      </span>
                      {note.pinned && (
                        <Pin className="h-3.5 w-3.5 shrink-0 text-[#FFDA66]" />
                      )}
                    </div>

                    <p className="line-clamp-2 text-[11.5px] leading-[1.4] text-white/55">
                      {note.content || 'Empty note…'}
                    </p>

                    <div className="flex items-center justify-between gap-2 pt-0.5 text-[10.5px] text-white/45">
                      <div className="flex min-w-0 items-center gap-1.5">
                        <span className="rounded-full bg-white/[0.06] px-2 py-0.5 text-white/70">
                          {note.folder}
                        </span>
                        {linkedProjectName && (
                          <span className="truncate text-[#A9BCE1]">
                            • {linkedProjectName}
                          </span>
                        )}
                      </div>
                      <span className="shrink-0">
                        {formatRelativeTime(note.updatedAt)}
                      </span>
                    </div>
                  </button>
                );
              })
            )}
          </div>
        </section>

        {/* Note Editor */}
        <section
          className="col-span-8 flex min-h-0 flex-col overflow-hidden rounded-[25px]"
          style={{
            background: 'var(--bg-card)',
            border: 'var(--border-card)',
            backdropFilter: 'blur(var(--blur-card))',
            WebkitBackdropFilter: 'blur(var(--blur-card))',
          }}
        >
          {!selectedNote ? (
            <div className="flex flex-1 items-center justify-center text-[13px] text-white/50">
              Select a note or click New Note to start writing.
            </div>
          ) : (
            <>
              <div
                className="flex h-[42px] shrink-0 items-center justify-between px-[16px]"
                style={{ background: 'var(--bg-card-header)' }}
              >
                <div className="flex items-center gap-2 text-[12px] text-white/60">
                  <span>
                    Updated {formatRelativeTime(selectedNote.updatedAt)}
                  </span>
                  {hasUnsavedChanges && (
                    <span className="rounded-full bg-[#FFDA66]/15 px-2 py-0.5 text-[10.5px] text-[#FFDA66]">
                      Unsaved
                    </span>
                  )}
                </div>

                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => handleTogglePin(selectedNote)}
                    className="flex cursor-pointer items-center gap-1 rounded-full border border-white/15 bg-white/[0.06] px-2.5 py-1 text-[11px] text-white/85 transition-colors hover:bg-white/[0.14]"
                  >
                    {selectedNote.pinned ? (
                      <>
                        <PinOff className="h-3 w-3 text-[#FFDA66]" />
                        <span>Unpin</span>
                      </>
                    ) : (
                      <>
                        <Pin className="h-3 w-3" />
                        <span>Pin</span>
                      </>
                    )}
                  </button>

                  <button
                    type="button"
                    onClick={handleSave}
                    disabled={saving || !hasUnsavedChanges}
                    className="flex cursor-pointer items-center gap-1 rounded-full border border-white/25 bg-white/15 px-3 py-1 text-[11px] font-medium text-white transition-colors hover:bg-white/25 disabled:cursor-default disabled:opacity-45"
                  >
                    <Save className="h-3 w-3" />
                    <span>{saving ? 'Saving…' : 'Save'}</span>
                  </button>

                  {confirmDeleteId === selectedNote.id ? (
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => handleDelete(selectedNote)}
                        className="cursor-pointer rounded-full bg-red-500/80 px-2.5 py-1 text-[11px] font-medium text-white hover:bg-red-500"
                      >
                        Confirm
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirmDeleteId(null)}
                        className="cursor-pointer rounded-full bg-white/10 px-2 py-1 text-[11px] text-white/80 hover:bg-white/20"
                      >
                        Cancel
                      </button>
                    </div>
                  ) : (
                    <button
                      type="button"
                      onClick={() => setConfirmDeleteId(selectedNote.id)}
                      aria-label="Delete note"
                      className="cursor-pointer rounded-full border border-red-400/25 bg-red-500/10 p-1.5 text-red-300 transition-colors hover:bg-red-500/25"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>
              </div>

              <div
                className="flex flex-1 flex-col gap-3 p-[18px]"
                onKeyDown={(e) => {
                  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
                    e.preventDefault();
                    void handleSave();
                  }
                }}
              >
                <input
                  type="text"
                  value={draftTitle}
                  onChange={(e) => setDraftTitle(e.target.value)}
                  placeholder="Note title…"
                  aria-label="Note title"
                  className="bg-transparent text-[20px] font-semibold tracking-[-0.01em] text-white placeholder:text-white/30 focus:outline-none"
                />

                <div className="flex flex-wrap items-center gap-3">
                  <label className="flex items-center gap-1.5 rounded-full border border-white/15 bg-[#222834] px-3 py-1 text-[11.5px] text-white/80">
                    <Folder className="h-3.5 w-3.5 text-white/50" />
                    <select
                      aria-label="Note folder"
                      value={draftFolder}
                      onChange={(e) => setDraftFolder(e.target.value)}
                      className="cursor-pointer bg-transparent text-white focus:outline-none"
                    >
                      {folderOptions.map((f) => (
                        <option key={f} value={f} className="bg-[#141B25]">
                          {f}
                        </option>
                      ))}
                    </select>
                  </label>

                  <label className="flex items-center gap-1.5 rounded-full border border-white/15 bg-[#222834] px-3 py-1 text-[11.5px] text-white/80">
                    <FolderKanban className="h-3.5 w-3.5 text-[#A9BCE1]" />
                    <select
                      aria-label="Linked project"
                      value={draftProjectId}
                      onChange={(e) => setDraftProjectId(e.target.value)}
                      className="cursor-pointer bg-transparent text-white focus:outline-none"
                    >
                      <option value="" className="bg-[#141B25]">
                        No linked project
                      </option>
                      {activeProjects.map((p) => (
                        <option key={p.id} value={p.id} className="bg-[#141B25]">
                          {p.name}
                        </option>
                      ))}
                    </select>
                  </label>
                </div>

                <textarea
                  value={draftContent}
                  onChange={(e) => setDraftContent(e.target.value)}
                  placeholder="Write your note here… (Ctrl+S to save)"
                  aria-label="Note content"
                  className="nexus-scroll min-h-0 flex-1 resize-none rounded-[16px] border border-white/10 bg-[#222834]/65 p-4 text-[13.5px] leading-[1.65] text-white/90 placeholder:text-white/30 focus:border-white/25 focus:outline-none"
                />
              </div>
            </>
          )}
        </section>
      </div>
    </div>
  );
}
