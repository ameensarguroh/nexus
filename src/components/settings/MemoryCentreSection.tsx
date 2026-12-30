import { useCallback, useEffect, useState } from 'react';
import {
  Brain,
  Download,
  Edit3,
  Plus,
  Search,
  Trash2,
  X,
  AlertTriangle,
} from 'lucide-react';
import { getErrorMessage, nexusApi } from '../../services/api';
import type {
  MemoryCategory,
  MemoryEntity,
  MemoryRecord,
  MemorySettings,
} from '../../types/models';
import { formatRelativeTime } from '../../utils/dateFormat';

const CATEGORIES: { id: MemoryCategory | 'all'; label: string }[] = [
  { id: 'all', label: 'All' },
  { id: 'personal', label: 'Personal' },
  { id: 'people', label: 'People' },
  { id: 'business', label: 'Business' },
  { id: 'client', label: 'Clients' },
  { id: 'project', label: 'Projects' },
  { id: 'date', label: 'Dates' },
  { id: 'preference', label: 'Preferences' },
  { id: 'plan', label: 'Plans' },
];

interface MemoryCentreSectionProps {
  onNotify: (msg: string) => void;
}

export function MemoryCentreSection({ onNotify }: MemoryCentreSectionProps) {
  const [memories, setMemories] = useState<MemoryRecord[]>([]);
  const [entities, setEntities] = useState<MemoryEntity[]>([]);
  const [settings, setSettings] = useState<MemorySettings | null>(null);
  const [category, setCategory] = useState<MemoryCategory | 'all'>('all');
  const [query, setQuery] = useState('');
  const [loading, setLoading] = useState(true);
  const [importing, setImporting] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);

  // Add / Edit form state
  const [editing, setEditing] = useState<MemoryRecord | null>(null);
  const [showAdd, setShowAdd] = useState(false);
  const [formCategory, setFormCategory] = useState<MemoryCategory>('personal');
  const [formSubject, setFormSubject] = useState('');
  const [formFact, setFormFact] = useState('');
  const [saving, setSaving] = useState(false);

  const loadData = useCallback(async () => {
    setLoading(true);
    try {
      const [mems, ents, sets] = await Promise.all([
        nexusApi.listMemories(category, query),
        nexusApi.listMemoryEntities(),
        nexusApi.getMemorySettings(),
      ]);
      setMemories(mems);
      setEntities(ents);
      setSettings(sets);
    } catch (err) {
      onNotify(getErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [category, query, onNotify]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  const openAdd = () => {
    setEditing(null);
    setFormCategory('personal');
    setFormSubject('');
    setFormFact('');
    setShowAdd(true);
  };

  const openEdit = (mem: MemoryRecord) => {
    setEditing(mem);
    setFormCategory(mem.category);
    setFormSubject(mem.subject);
    setFormFact(mem.fact);
    setShowAdd(true);
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!formSubject.trim() || !formFact.trim()) {
      onNotify('Subject and fact are required.');
      return;
    }
    setSaving(true);
    try {
      if (editing) {
        await nexusApi.updateMemory({
          id: editing.id,
          category: formCategory,
          subject: formSubject.trim(),
          fact: formFact.trim(),
        });
        onNotify(`Updated memory for "${formSubject.trim()}"`);
      } else {
        await nexusApi.createMemory({
          category: formCategory,
          subject: formSubject.trim(),
          fact: formFact.trim(),
          sourceType: 'manual',
          sourceLabel: 'Memory Centre',
        });
        onNotify(`Saved memory for "${formSubject.trim()}"`);
      }
      setShowAdd(false);
      await loadData();
    } catch (err) {
      onNotify(getErrorMessage(err));
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async (mem: MemoryRecord) => {
    try {
      await nexusApi.deleteMemory(mem.id);
      onNotify(`Forgot memory for "${mem.subject}"`);
      await loadData();
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleImportNotes = async () => {
    setImporting(true);
    try {
      const res = await nexusApi.importMemoriesFromNotes();
      onNotify(
        `Imported ${res.importedCount} memories from your notes (${res.entityCount} entities indexed).`
      );
      await loadData();
    } catch (err) {
      onNotify(getErrorMessage(err));
    } finally {
      setImporting(false);
    }
  };

  const handleToggleAutoSuggest = async () => {
    if (!settings) return;
    try {
      const updated = await nexusApi.updateMemorySettings(!settings.autoSuggest);
      setSettings(updated);
      onNotify(
        updated.autoSuggest
          ? 'Automatic memory suggestions enabled'
          : 'Automatic memory suggestions disabled'
      );
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleClearAll = async () => {
    try {
      const count = await nexusApi.clearAllMemories();
      setConfirmClear(false);
      onNotify(`Cleared ${count} persistent memory record(s).`);
      await loadData();
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  return (
    <div className="rounded-[20px] border border-white/15 bg-[#222834]/90 p-5">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="flex items-start gap-3">
          <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-full border border-white/15 bg-white/[0.08]">
            <Brain className="h-5 w-5 text-[#A9BCE1]" />
          </div>
          <div>
            <h3 className="text-[15px] font-semibold text-white">
              Memory Centre
            </h3>
            <p className="mt-0.5 text-[12.5px] text-white/60">
              Persistent facts, people, businesses, and goals NEXUS recalls across conversations and restarts.
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={handleToggleAutoSuggest}
            className={`cursor-pointer rounded-full border px-3 py-1 text-[11.5px] transition-colors ${
              settings?.autoSuggest
                ? 'border-emerald-400/35 bg-emerald-400/15 text-emerald-200'
                : 'border-white/15 bg-white/5 text-white/60'
            }`}
          >
            Auto-suggest: {settings?.autoSuggest ? 'On' : 'Off'}
          </button>

          <button
            type="button"
            onClick={handleImportNotes}
            disabled={importing}
            className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/20 bg-white/10 px-3 py-1 text-[12px] font-medium text-white hover:bg-white/20 disabled:opacity-50"
          >
            <Download className="h-3.5 w-3.5" />
            <span>{importing ? 'Importing…' : 'Import from Notes'}</span>
          </button>

          <button
            type="button"
            onClick={openAdd}
            className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/25 bg-white/15 px-3 py-1 text-[12px] font-medium text-white hover:bg-white/25"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>Add Memory</span>
          </button>
        </div>
      </div>

      {/* Search + Category filter */}
      <div className="mt-4 flex flex-col gap-2.5">
        <div className="relative">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-white/40" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search memories (e.g., Alex, Studio App, Acme Labs)…"
            className="w-full rounded-[10px] border border-white/15 bg-[#141B25]/80 py-2 pl-9 pr-3 text-[12.5px] text-white placeholder:text-white/35 focus:border-white/35 focus:outline-none"
          />
        </div>

        <div className="flex flex-wrap gap-1.5">
          {CATEGORIES.map((c) => {
            const active = category === c.id;
            return (
              <button
                key={c.id}
                type="button"
                onClick={() => setCategory(c.id)}
                className={`cursor-pointer rounded-full px-2.5 py-0.5 text-[11px] font-medium transition-colors ${
                  active
                    ? 'bg-white/20 text-white'
                    : 'bg-white/[0.06] text-white/60 hover:bg-white/10 hover:text-white'
                }`}
              >
                {c.label}
              </button>
            );
          })}
        </div>
      </div>

      {/* Known Entities Strip */}
      {entities.length > 0 && (
        <div className="mt-3 flex flex-wrap items-center gap-1.5">
          <span className="text-[11px] text-white/45">Entities:</span>
          {entities.slice(0, 12).map((ent) => (
            <button
              key={ent.id}
              type="button"
              onClick={() => setQuery(ent.name)}
              className="cursor-pointer rounded-full border border-[#A9BCE1]/25 bg-[#A9BCE1]/10 px-2 py-0.5 text-[10.5px] text-[#A9BCE1] hover:bg-[#A9BCE1]/20"
            >
              {ent.name} · {ent.entityType}
            </button>
          ))}
        </div>
      )}

      {/* Memories List */}
      <div className="nexus-scroll mt-4 flex max-h-[300px] flex-col gap-2 overflow-y-auto pr-1">
        {loading ? (
          <div className="py-6 text-center text-[12.5px] text-white/50">
            Loading memories…
          </div>
        ) : memories.length === 0 ? (
          <div className="rounded-[12px] border border-dashed border-white/15 py-6 text-center text-[12.5px] text-white/50">
            No saved memories match yet. Click <strong>Import from Notes</strong> or say <em>"Remember this: …"</em> in chat.
          </div>
        ) : (
          memories.map((mem) => (
            <div
              key={mem.id}
              className="flex items-start justify-between gap-3 rounded-[12px] border border-white/10 bg-[#141B25]/70 px-3.5 py-2.5"
            >
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-[12.5px] font-semibold text-white">
                    {mem.subject}
                  </span>
                  <span className="rounded-full bg-white/[0.08] px-2 py-0.5 text-[10px] capitalize text-[#A9BCE1]">
                    {mem.category}
                  </span>
                  {mem.sourceLabel && (
                    <span className="text-[10.5px] text-white/45">
                      {mem.sourceLabel}
                    </span>
                  )}
                  {!mem.sourceAvailable && (
                    <span className="flex items-center gap-1 rounded-full bg-amber-500/15 px-2 py-0.5 text-[10px] text-amber-300">
                      <AlertTriangle className="h-2.5 w-2.5" />
                      Source deleted
                    </span>
                  )}
                  <span className="text-[10px] text-white/35">
                    {formatRelativeTime(mem.updatedAt)}
                  </span>
                </div>
                <p className="mt-1 text-[12.5px] text-white/80">{mem.fact}</p>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  onClick={() => openEdit(mem)}
                  aria-label="Edit memory"
                  className="cursor-pointer rounded-full p-1.5 text-white/50 hover:bg-white/10 hover:text-white"
                >
                  <Edit3 className="h-3.5 w-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => handleDelete(mem)}
                  aria-label="Delete memory"
                  className="cursor-pointer rounded-full p-1.5 text-red-300/70 hover:bg-red-500/20 hover:text-red-200"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
          ))
        )}
      </div>

      {/* Clear All footer */}
      {memories.length > 0 && (
        <div className="mt-3 flex items-center justify-between border-t border-white/10 pt-3">
          <span className="text-[11.5px] text-white/45">
            {memories.length} memory record(s) stored locally in SQLite
          </span>
          {confirmClear ? (
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={handleClearAll}
                className="cursor-pointer rounded-full bg-red-500/80 px-3 py-1 text-[11px] font-medium text-white hover:bg-red-500"
              >
                Confirm Clear All
              </button>
              <button
                type="button"
                onClick={() => setConfirmClear(false)}
                className="cursor-pointer rounded-full bg-white/10 px-3 py-1 text-[11px] text-white/80 hover:bg-white/20"
              >
                Cancel
              </button>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setConfirmClear(true)}
              className="cursor-pointer text-[11.5px] text-red-300/75 hover:text-red-200"
            >
              Clear All Memories
            </button>
          )}
        </div>
      )}

      {/* Add / Edit Modal */}
      {showAdd && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm"
          role="dialog"
          aria-modal="true"
        >
          <form
            onSubmit={handleSave}
            className="w-full max-w-[460px] rounded-[22px] border border-white/20 bg-[#141B25]/95 p-5 shadow-2xl"
          >
            <div className="mb-3 flex items-center justify-between">
              <h4 className="text-[15px] font-semibold text-white">
                {editing ? 'Edit Memory' : 'Add Persistent Memory'}
              </h4>
              <button
                type="button"
                onClick={() => setShowAdd(false)}
                className="cursor-pointer rounded-full p-1 text-white/60 hover:bg-white/10 hover:text-white"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="flex flex-col gap-3">
              <div className="grid grid-cols-2 gap-2.5">
                <label className="flex flex-col gap-1 text-[12px] text-white/70">
                  <span>Subject / Entity *</span>
                  <input
                    type="text"
                    value={formSubject}
                    onChange={(e) => setFormSubject(e.target.value)}
                    placeholder="e.g., Alex / Studio App"
                    className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/40 focus:outline-none"
                  />
                </label>
                <label className="flex flex-col gap-1 text-[12px] text-white/70">
                  <span>Category</span>
                  <select
                    value={formCategory}
                    onChange={(e) =>
                      setFormCategory(e.target.value as MemoryCategory)
                    }
                    className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] capitalize text-white focus:border-white/40 focus:outline-none"
                  >
                    {CATEGORIES.filter((c) => c.id !== 'all').map((c) => (
                      <option key={c.id} value={c.id} className="bg-[#141B25]">
                        {c.label}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
              <label className="flex flex-col gap-1 text-[12px] text-white/70">
                <span>Fact to Remember *</span>
                <textarea
                  rows={3}
                  value={formFact}
                  onChange={(e) => setFormFact(e.target.value)}
                  placeholder="Write a concise, clear fact…"
                  className="resize-none rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/40 focus:outline-none"
                />
              </label>
            </div>

            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setShowAdd(false)}
                className="cursor-pointer rounded-full border border-white/15 bg-white/5 px-4 py-1.5 text-[12px] text-white/80 hover:bg-white/10"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={saving}
                className="cursor-pointer rounded-full border border-white/25 bg-white/15 px-4 py-1.5 text-[12px] font-medium text-white hover:bg-white/25 disabled:opacity-50"
              >
                {saving ? 'Saving…' : editing ? 'Save Changes' : 'Save Memory'}
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
}
