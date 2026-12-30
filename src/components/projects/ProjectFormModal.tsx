import { useState } from 'react';
import { X } from 'lucide-react';
import type {
  CreateProjectInput,
  PriorityLevel,
  Project,
  ProjectStatus,
  UpdateProjectInput,
} from '../../types/models';

const PROJECT_COLORS = ['#A9BCE1', '#FFDA66', '#8CE0C5', '#C7A9E1', '#F29B9B'];
const PROJECT_STATUSES: ProjectStatus[] = [
  'Planning',
  'Active',
  'On Hold',
  'Completed',
];
const PRIORITIES: PriorityLevel[] = ['low', 'normal', 'high'];

interface ProjectFormModalProps {
  initialProject?: Project | null;
  onClose: () => void;
  onSave: (
    data: CreateProjectInput | UpdateProjectInput
  ) => Promise<void>;
}

export function ProjectFormModal({
  initialProject,
  onClose,
  onSave,
}: ProjectFormModalProps) {
  const isEdit = Boolean(initialProject);
  const [name, setName] = useState(initialProject?.name ?? '');
  const [description, setDescription] = useState(
    initialProject?.description ?? ''
  );
  const [phase, setPhase] = useState(initialProject?.phase ?? 'Planning');
  const [status, setStatus] = useState<ProjectStatus>(
    initialProject?.status ?? 'Active'
  );
  const [priority, setPriority] = useState<PriorityLevel>(
    initialProject?.priority ?? 'normal'
  );
  const [startDate, setStartDate] = useState(
    initialProject?.startDate ?? ''
  );
  const [targetDeadline, setTargetDeadline] = useState(
    initialProject?.targetDeadline ?? ''
  );
  const [color, setColor] = useState(initialProject?.color ?? '#A9BCE1');
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmedName = name.trim();
    if (!trimmedName) {
      setError('Project name is required.');
      return;
    }
    if (startDate && targetDeadline && targetDeadline < startDate) {
      setError('Target deadline cannot be earlier than start date.');
      return;
    }

    setSubmitting(true);
    setError(null);
    try {
      if (isEdit && initialProject) {
        await onSave({
          id: initialProject.id,
          name: trimmedName,
          description: description.trim(),
          phase: phase.trim() || 'Active',
          status,
          priority,
          startDate: startDate || null,
          targetDeadline: targetDeadline || null,
          color,
        });
      } else {
        await onSave({
          name: trimmedName,
          description: description.trim(),
          phase: phase.trim() || 'Planning',
          status,
          priority,
          startDate: startDate || null,
          targetDeadline: targetDeadline || null,
          color,
        });
      }
      onClose();
    } catch (err) {
      setError(typeof err === 'string' ? err : (err as Error).message);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm"
      role="dialog"
      aria-modal="true"
      aria-label={isEdit ? 'Edit Project' : 'New Project'}
    >
      <form
        onSubmit={handleSubmit}
        className="w-full max-w-[480px] rounded-[25px] border border-white/20 bg-[#141B25]/95 p-5 shadow-2xl"
      >
        <div className="mb-4 flex items-center justify-between">
          <h3 className="text-[16px] font-semibold text-white">
            {isEdit ? 'Edit Project' : 'Create Project'}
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
            <span>Project Name *</span>
            <input
              type="text"
              autoFocus
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g., NEXUS OS"
              className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:border-white/40 focus:outline-none"
            />
          </label>

          <label className="flex flex-col gap-1 text-[12px] text-white/70">
            <span>Description</span>
            <textarea
              rows={2}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Short project scope or objective…"
              className="resize-none rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:border-white/40 focus:outline-none"
            />
          </label>

          <div className="grid grid-cols-2 gap-3">
            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Status</span>
              <select
                value={status}
                onChange={(e) => setStatus(e.target.value as ProjectStatus)}
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/40 focus:outline-none"
              >
                {PROJECT_STATUSES.map((s) => (
                  <option key={s} value={s} className="bg-[#141B25]">
                    {s}
                  </option>
                ))}
              </select>
            </label>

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
          </div>

          <div className="grid grid-cols-2 gap-3">
            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Start Date</span>
              <input
                type="date"
                value={startDate}
                onChange={(e) => setStartDate(e.target.value)}
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/40 focus:outline-none"
              />
            </label>

            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Target Deadline</span>
              <input
                type="date"
                value={targetDeadline}
                onChange={(e) => setTargetDeadline(e.target.value)}
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/40 focus:outline-none"
              />
            </label>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Phase Label</span>
              <input
                type="text"
                value={phase}
                onChange={(e) => setPhase(e.target.value)}
                placeholder="e.g., Design Handoff"
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/40 focus:outline-none"
              />
            </label>

            <div className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Accent Color</span>
              <div className="flex h-[36px] items-center gap-2">
                {PROJECT_COLORS.map((swatch) => (
                  <button
                    key={swatch}
                    type="button"
                    onClick={() => setColor(swatch)}
                    aria-label={`Select color ${swatch}`}
                    className={`h-6 w-6 cursor-pointer rounded-full border-2 transition-transform ${
                      color === swatch
                        ? 'scale-110 border-white'
                        : 'border-transparent hover:scale-105'
                    }`}
                    style={{ backgroundColor: swatch }}
                  />
                ))}
              </div>
            </div>
          </div>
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
            {submitting ? 'Saving…' : isEdit ? 'Save Changes' : 'Create Project'}
          </button>
        </div>
      </form>
    </div>
  );
}
