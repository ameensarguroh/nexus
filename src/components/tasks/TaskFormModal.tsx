import { useState } from 'react';
import { X } from 'lucide-react';
import type {
  CreateTaskInput,
  PriorityLevel,
  Project,
  Task,
  UpdateTaskInput,
  WorkStatus,
} from '../../types/models';

const CATEGORIES = ['Personal', 'University', 'Business', 'NEXUS'];
const PRIORITIES: PriorityLevel[] = ['high', 'normal', 'low'];
const STATUSES: { value: WorkStatus; label: string }[] = [
  { value: 'pending', label: 'Pending' },
  { value: 'in_progress', label: 'In Progress' },
  { value: 'completed', label: 'Completed' },
];

function toInputDateTime(iso: string | null): string {
  if (!iso) return '';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso.slice(0, 16);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(
    date.getDate()
  )}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

interface TaskFormModalProps {
  initialTask?: Task | null;
  projects: Project[];
  onClose: () => void;
  onSave: (payload: CreateTaskInput | UpdateTaskInput) => Promise<void>;
}

export function TaskFormModal({
  initialTask,
  projects,
  onClose,
  onSave,
}: TaskFormModalProps) {
  const isEdit = Boolean(initialTask);
  const [title, setTitle] = useState(initialTask?.title ?? '');
  const [description, setDescription] = useState(
    initialTask?.description ?? ''
  );
  const [category, setCategory] = useState(initialTask?.category ?? 'Personal');
  const [priority, setPriority] = useState<PriorityLevel>(
    initialTask?.priority ?? 'normal'
  );
  const [status, setStatus] = useState<WorkStatus>(
    initialTask?.status ?? 'pending'
  );
  const [projectId, setProjectId] = useState(initialTask?.projectId ?? '');
  const [dueAt, setDueAt] = useState(
    toInputDateTime(initialTask?.dueAt ?? null)
  );
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = title.trim();
    if (!trimmed) {
      setError('Task title is required.');
      return;
    }

    setSubmitting(true);
    setError(null);
    try {
      const normalizedDue = dueAt
        ? new Date(dueAt).toISOString()
        : null;

      if (isEdit && initialTask) {
        await onSave({
          id: initialTask.id,
          title: trimmed,
          description: description.trim(),
          category,
          priority,
          status,
          projectId: projectId || null,
          dueAt: normalizedDue,
        });
      } else {
        await onSave({
          title: trimmed,
          description: description.trim(),
          category,
          priority,
          projectId: projectId || null,
          dueAt: normalizedDue,
        });
      }
      onClose();
    } catch (err) {
      setError(typeof err === 'string' ? err : (err as Error).message);
    } finally {
      setSubmitting(false);
    }
  };

  const activeProjects = projects.filter((p) => !p.archived);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm"
      role="dialog"
      aria-modal="true"
      aria-label={isEdit ? 'Edit Task' : 'New Task'}
    >
      <form
        onSubmit={handleSubmit}
        className="w-full max-w-[480px] rounded-[25px] border border-white/20 bg-[#141B25]/95 p-5 shadow-2xl"
      >
        <div className="mb-4 flex items-center justify-between">
          <h3 className="text-[16px] font-semibold text-white">
            {isEdit ? 'Edit Task' : 'Create Task'}
          </h3>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close modal"
            className="cursor-pointer rounded-full p-1 text-white/60 transition-colors hover:bg-white/10 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {error && (
          <div className="mb-3 rounded-[10px] border border-red-400/30 bg-red-500/15 px-3 py-2 text-[12px] text-red-200">
            {error}
          </div>
        )}

        <div className="flex flex-col gap-3">
          <label className="flex flex-col gap-1 text-[12px] text-white/70">
            <span>Task Title *</span>
            <input
              type="text"
              autoFocus
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="e.g., Finalize OS Lab 4 Report"
              className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:border-white/40 focus:outline-none"
            />
          </label>

          <label className="flex flex-col gap-1 text-[12px] text-white/70">
            <span>Description</span>
            <textarea
              rows={2}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Optional notes or acceptance criteria…"
              className="resize-none rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:border-white/40 focus:outline-none"
            />
          </label>

          <div className="grid grid-cols-2 gap-3">
            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Priority</span>
              <select
                value={priority}
                onChange={(e) => setPriority(e.target.value as PriorityLevel)}
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] capitalize text-white focus:border-white/40 focus:outline-none"
              >
                {PRIORITIES.map((p) => (
                  <option key={p} value={p} className="bg-[#141B25] capitalize">
                    {p}
                  </option>
                ))}
              </select>
            </label>

            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Category</span>
              <select
                value={category}
                onChange={(e) => setCategory(e.target.value)}
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/40 focus:outline-none"
              >
                {CATEGORIES.map((c) => (
                  <option key={c} value={c} className="bg-[#141B25]">
                    {c}
                  </option>
                ))}
              </select>
            </label>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Due Date & Time</span>
              <input
                type="datetime-local"
                value={dueAt}
                onChange={(e) => setDueAt(e.target.value)}
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[12.5px] text-white focus:border-white/40 focus:outline-none"
              />
            </label>

            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Linked Project</span>
              <select
                value={projectId}
                onChange={(e) => setProjectId(e.target.value)}
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/40 focus:outline-none"
              >
                <option value="" className="bg-[#141B25]">
                  None
                </option>
                {activeProjects.map((p) => (
                  <option key={p.id} value={p.id} className="bg-[#141B25]">
                    {p.name}
                  </option>
                ))}
              </select>
            </label>
          </div>

          {isEdit && (
            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Status</span>
              <select
                value={status}
                onChange={(e) => setStatus(e.target.value as WorkStatus)}
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/40 focus:outline-none"
              >
                {STATUSES.map((s) => (
                  <option key={s.value} value={s.value} className="bg-[#141B25]">
                    {s.label}
                  </option>
                ))}
              </select>
            </label>
          )}
        </div>

        <div className="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="cursor-pointer rounded-full border border-white/15 bg-white/5 px-4 py-1.5 text-[12.5px] font-medium text-white/80 transition-colors hover:bg-white/10"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={submitting}
            className="cursor-pointer rounded-full border border-white/25 bg-white/15 px-4 py-1.5 text-[12.5px] font-medium text-white transition-all hover:bg-white/25 disabled:opacity-50"
          >
            {submitting ? 'Saving…' : isEdit ? 'Save Changes' : 'Create Task'}
          </button>
        </div>
      </form>
    </div>
  );
}
