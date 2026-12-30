import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Archive,
  ArchiveRestore,
  ArrowDown,
  ArrowUp,
  Calendar,
  CheckCircle2,
  Circle,
  Edit3,
  FolderKanban,
  Plus,
  Trash2,
} from 'lucide-react';
import { useProjects } from '../../hooks/useProjects';
import { useTasks } from '../../hooks/useTasks';
import { getErrorMessage } from '../../services/api';
import type {
  CreateProjectInput,
  PriorityLevel,
  Project,
  ProjectMilestone,
  ProjectStatus,
  Task,
  UpdateProjectInput,
} from '../../types/models';
import { ProjectFormModal } from './ProjectFormModal';

interface ProjectsViewProps {
  onDataChanged: () => Promise<void>;
  onOpenTasks: () => void;
  onNotify: (msg: string) => void;
}

type StatusFilter = 'All' | ProjectStatus | 'Archived';
type SortKey = 'updated' | 'deadline' | 'priority' | 'progress';

const PRIORITY_WEIGHT: Record<PriorityLevel, number> = {
  high: 3,
  normal: 2,
  low: 1,
};

export function ProjectsView({
  onDataChanged,
  onOpenTasks,
  onNotify,
}: ProjectsViewProps) {
  const {
    projects,
    loading,
    error,
    refresh: refreshProjects,
    createProject,
    updateProject,
    deleteProject,
    listMilestones,
    createMilestone,
    updateMilestone,
    deleteMilestone,
    reorderMilestones,
  } = useProjects();

  const { tasks, toggleTaskStatus } = useTasks();

  const [statusFilter, setStatusFilter] = useState<StatusFilter>('All');
  const [priorityFilter, setPriorityFilter] = useState<'all' | PriorityLevel>('all');
  const [sortBy, setSortBy] = useState<SortKey>('updated');
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const [modalProject, setModalProject] = useState<Project | null | 'new'>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  // Milestones for selected project
  const [milestones, setMilestones] = useState<ProjectMilestone[]>([]);
  const [milestonesLoading, setMilestonesLoading] = useState(false);
  const [newMilestoneTitle, setNewMilestoneTitle] = useState('');
  const [newMilestoneDue, setNewMilestoneDue] = useState('');
  const [editingMilestoneId, setEditingMilestoneId] = useState<string | null>(null);
  const [editingMilestoneTitle, setEditingMilestoneTitle] = useState('');

  const filteredProjects = useMemo(() => {
    return projects
      .filter((p) => {
        if (statusFilter === 'Archived') return p.archived;
        if (p.archived) return false;
        if (statusFilter !== 'All' && p.status !== statusFilter) return false;
        if (priorityFilter !== 'all' && p.priority !== priorityFilter) return false;
        return true;
      })
      .sort((a, b) => {
        if (sortBy === 'deadline') {
          if (!a.targetDeadline && !b.targetDeadline) return 0;
          if (!a.targetDeadline) return 1;
          if (!b.targetDeadline) return -1;
          return a.targetDeadline.localeCompare(b.targetDeadline);
        }
        if (sortBy === 'priority') {
          return PRIORITY_WEIGHT[b.priority] - PRIORITY_WEIGHT[a.priority];
        }
        if (sortBy === 'progress') {
          return b.progress - a.progress;
        }
        return b.updatedAt.localeCompare(a.updatedAt);
      });
  }, [projects, statusFilter, priorityFilter, sortBy]);

  const selectedProject = useMemo(
    () =>
      filteredProjects.find((p) => p.id === selectedId) ??
      filteredProjects[0] ??
      null,
    [filteredProjects, selectedId]
  );

  const loadSelectedMilestones = useCallback(
    async (projectId: string) => {
      setMilestonesLoading(true);
      try {
        const list = await listMilestones(projectId);
        setMilestones(list);
      } catch (err) {
        onNotify(getErrorMessage(err));
      } finally {
        setMilestonesLoading(false);
      }
    },
    [listMilestones, onNotify]
  );

  useEffect(() => {
    if (selectedProject) {
      void loadSelectedMilestones(selectedProject.id);
      setConfirmDeleteId(null);
    } else {
      setMilestones([]);
    }
  }, [selectedProject?.id, loadSelectedMilestones]);

  const linkedTasks = useMemo(
    () =>
      selectedProject
        ? tasks.filter((t) => t.projectId === selectedProject.id)
        : [],
    [tasks, selectedProject]
  );

  const handleSaveProject = async (
    payload: CreateProjectInput | UpdateProjectInput
  ) => {
    if ('id' in payload) {
      await updateProject(payload);
      onNotify(`Updated "${payload.name ?? 'project'}"`);
    } else {
      const created = await createProject(payload);
      setSelectedId(created.id);
      onNotify(`Created "${created.name}"`);
    }
    await onDataChanged();
  };

  const handleArchiveToggle = async (project: Project) => {
    try {
      await updateProject({ id: project.id, archived: !project.archived });
      await onDataChanged();
      onNotify(
        project.archived
          ? `Restored "${project.name}"`
          : `Archived "${project.name}"`
      );
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleDeleteProject = async (project: Project) => {
    try {
      await deleteProject(project.id);
      setConfirmDeleteId(null);
      setSelectedId(null);
      await onDataChanged();
      onNotify(`Deleted "${project.name}"`);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleAddMilestone = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedProject) return;
    const title = newMilestoneTitle.trim();
    if (!title) return;

    try {
      await createMilestone({
        projectId: selectedProject.id,
        title,
        dueAt: newMilestoneDue || null,
      });
      setNewMilestoneTitle('');
      setNewMilestoneDue('');
      await Promise.all([
        loadSelectedMilestones(selectedProject.id),
        refreshProjects(),
        onDataChanged(),
      ]);
      onNotify(`Added milestone "${title}"`);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleToggleMilestone = async (ms: ProjectMilestone) => {
    if (!selectedProject) return;
    try {
      await updateMilestone({ id: ms.id, completed: !ms.completed });
      await Promise.all([
        loadSelectedMilestones(selectedProject.id),
        refreshProjects(),
        onDataChanged(),
      ]);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleSaveMilestoneTitle = async (ms: ProjectMilestone) => {
    if (!selectedProject) return;
    const trimmed = editingMilestoneTitle.trim();
    if (!trimmed) {
      setEditingMilestoneId(null);
      return;
    }
    try {
      await updateMilestone({ id: ms.id, title: trimmed });
      setEditingMilestoneId(null);
      await Promise.all([
        loadSelectedMilestones(selectedProject.id),
        onDataChanged(),
      ]);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleMoveMilestone = async (index: number, direction: -1 | 1) => {
    if (!selectedProject) return;
    const targetIdx = index + direction;
    if (targetIdx < 0 || targetIdx >= milestones.length) return;

    const reordered = [...milestones];
    const [moved] = reordered.splice(index, 1);
    reordered.splice(targetIdx, 0, moved);
    setMilestones(reordered);

    try {
      await reorderMilestones(
        selectedProject.id,
        reordered.map((m) => m.id)
      );
    } catch (err) {
      onNotify(getErrorMessage(err));
      await loadSelectedMilestones(selectedProject.id);
    }
  };

  const handleDeleteMilestone = async (ms: ProjectMilestone) => {
    if (!selectedProject) return;
    try {
      await deleteMilestone(ms.id);
      await Promise.all([
        loadSelectedMilestones(selectedProject.id),
        refreshProjects(),
        onDataChanged(),
      ]);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleToggleLinkedTask = async (task: Task) => {
    try {
      await toggleTaskStatus(task);
      await Promise.all([refreshProjects(), onDataChanged()]);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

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
          {(
            ['All', 'Planning', 'Active', 'On Hold', 'Completed', 'Archived'] as const
          ).map((tab) => {
            const active = statusFilter === tab;
            return (
              <button
                key={tab}
                type="button"
                onClick={() => setStatusFilter(tab)}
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
                {tab}
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-2">
          <select
            aria-label="Filter by priority"
            value={priorityFilter}
            onChange={(e) =>
              setPriorityFilter(e.target.value as 'all' | PriorityLevel)
            }
            className="cursor-pointer rounded-full border border-white/15 bg-[#222834] px-3 py-1 text-[12px] text-white focus:outline-none"
          >
            <option value="all">Priority: All</option>
            <option value="high">High</option>
            <option value="normal">Normal</option>
            <option value="low">Low</option>
          </select>

          <select
            aria-label="Sort projects"
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value as SortKey)}
            className="cursor-pointer rounded-full border border-white/15 bg-[#222834] px-3 py-1 text-[12px] text-white focus:outline-none"
          >
            <option value="updated">Sort: Updated</option>
            <option value="deadline">Sort: Deadline</option>
            <option value="priority">Sort: Priority</option>
            <option value="progress">Sort: Progress</option>
          </select>

          <button
            type="button"
            onClick={() => setModalProject('new')}
            className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/25 bg-white/15 px-3.5 py-1 text-[12px] font-medium text-white transition-all duration-150 hover:bg-white/25 active:scale-[0.97]"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>New Project</span>
          </button>
        </div>
      </div>

      {/* Main Split: Project List + Project Details */}
      <div className="grid min-h-0 flex-1 grid-cols-12 gap-[10px]">
        {/* Left List */}
        <section
          className="col-span-5 flex min-h-0 flex-col overflow-hidden rounded-[25px]"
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
            <span className="text-[14px] font-medium text-white">Projects</span>
            <span className="text-[12px] text-white/55 tabular-nums">
              {filteredProjects.length}
            </span>
          </div>

          <div className="nexus-scroll flex flex-1 flex-col gap-[6px] overflow-y-auto p-[10px]">
            {loading ? (
              <div className="flex flex-1 items-center justify-center text-[13px] text-white/50">
                Loading projects…
              </div>
            ) : error ? (
              <div className="flex flex-1 items-center justify-center px-4 text-center text-[13px] text-red-300">
                {error}
              </div>
            ) : filteredProjects.length === 0 ? (
              <div className="flex flex-1 flex-col items-center justify-center gap-2 text-center text-[13px] text-white/55">
                <FolderKanban className="h-7 w-7 text-white/30" />
                <span>No projects match this filter.</span>
              </div>
            ) : (
              filteredProjects.map((project) => {
                const isSelected = selectedProject?.id === project.id;
                return (
                  <button
                    key={project.id}
                    type="button"
                    onClick={() => setSelectedId(project.id)}
                    className={`flex w-full cursor-pointer flex-col gap-2 rounded-[16px] border px-[14px] py-[11px] text-left transition-all duration-150 active:scale-[0.99] ${
                      isSelected
                        ? 'border-white/45 bg-[#2a3242]'
                        : 'border-white/15 bg-[#222834] hover:border-white/30 hover:bg-[#272f3d]'
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex min-w-0 items-center gap-2">
                        <span
                          className="h-2.5 w-2.5 shrink-0 rounded-full"
                          style={{ backgroundColor: project.color }}
                        />
                        <span className="truncate text-[13.5px] font-medium text-white">
                          {project.name}
                        </span>
                      </div>
                      <span className="shrink-0 rounded-full bg-white/[0.08] px-2 py-0.5 text-[10.5px] font-medium text-white/80">
                        {project.status}
                      </span>
                    </div>

                    <div className="h-[3px] w-full overflow-hidden rounded-full bg-white/10">
                      <div
                        className="h-full rounded-full transition-all duration-300"
                        style={{
                          width: `${project.progress}%`,
                          backgroundColor: project.color,
                        }}
                      />
                    </div>

                    <div className="flex items-center justify-between text-[11px] text-white/55">
                      <span className="capitalize">
                        {project.priority} priority
                      </span>
                      <span>
                        {project.targetDeadline
                          ? `Due ${project.targetDeadline}`
                          : `${project.progress}%`}
                      </span>
                    </div>
                  </button>
                );
              })
            )}
          </div>
        </section>

        {/* Right Details */}
        <section
          className="col-span-7 flex min-h-0 flex-col overflow-hidden rounded-[25px]"
          style={{
            background: 'var(--bg-card)',
            border: 'var(--border-card)',
            backdropFilter: 'blur(var(--blur-card))',
            WebkitBackdropFilter: 'blur(var(--blur-card))',
          }}
        >
          {!selectedProject ? (
            <div className="flex flex-1 items-center justify-center text-[13px] text-white/50">
              Select or create a project to view details.
            </div>
          ) : (
            <>
              <div
                className="flex h-[42px] shrink-0 items-center justify-between px-[16px]"
                style={{ background: 'var(--bg-card-header)' }}
              >
                <div className="flex min-w-0 items-center gap-2">
                  <span
                    className="h-2.5 w-2.5 shrink-0 rounded-full"
                    style={{ backgroundColor: selectedProject.color }}
                  />
                  <h2 className="truncate text-[14px] font-semibold text-white">
                    {selectedProject.name}
                  </h2>
                </div>

                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => setModalProject(selectedProject)}
                    title="Edit project"
                    className="flex cursor-pointer items-center gap-1 rounded-full border border-white/15 bg-white/[0.06] px-2.5 py-1 text-[11px] text-white/85 transition-colors hover:bg-white/[0.14]"
                  >
                    <Edit3 className="h-3 w-3" />
                    <span>Edit</span>
                  </button>

                  <button
                    type="button"
                    onClick={() => handleArchiveToggle(selectedProject)}
                    title={selectedProject.archived ? 'Restore' : 'Archive'}
                    className="flex cursor-pointer items-center gap-1 rounded-full border border-white/15 bg-white/[0.06] px-2.5 py-1 text-[11px] text-white/85 transition-colors hover:bg-white/[0.14]"
                  >
                    {selectedProject.archived ? (
                      <>
                        <ArchiveRestore className="h-3 w-3" />
                        <span>Restore</span>
                      </>
                    ) : (
                      <>
                        <Archive className="h-3 w-3" />
                        <span>Archive</span>
                      </>
                    )}
                  </button>

                  {confirmDeleteId === selectedProject.id ? (
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => handleDeleteProject(selectedProject)}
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
                      onClick={() => setConfirmDeleteId(selectedProject.id)}
                      title="Delete project"
                      className="cursor-pointer rounded-full border border-red-400/25 bg-red-500/10 p-1.5 text-red-300 transition-colors hover:bg-red-500/25"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>
              </div>

              <div className="nexus-scroll flex flex-1 flex-col gap-4 overflow-y-auto p-[16px]">
                {/* Overview & Progress */}
                <div className="rounded-[16px] border border-white/15 bg-[#222834]/80 p-3.5">
                  <p className="text-[13px] leading-[1.5] text-white/80">
                    {selectedProject.description || 'No description provided.'}
                  </p>

                  <div className="mt-3 flex flex-wrap items-center gap-3 text-[11.5px] text-white/65">
                    <span>
                      Status:{' '}
                      <strong className="text-white">
                        {selectedProject.status}
                      </strong>
                    </span>
                    <span>•</span>
                    <span className="capitalize">
                      Priority:{' '}
                      <strong className="text-white">
                        {selectedProject.priority}
                      </strong>
                    </span>
                    {selectedProject.targetDeadline && (
                      <>
                        <span>•</span>
                        <span className="flex items-center gap-1">
                          <Calendar className="h-3 w-3" />
                          Deadline: {selectedProject.targetDeadline}
                        </span>
                      </>
                    )}
                  </div>

                  <div className="mt-3">
                    <div className="mb-1 flex items-center justify-between text-[11.5px]">
                      <span className="text-white/65">
                        Progress ({selectedProject.completedTasks}/
                        {selectedProject.totalTasks} tasks •{' '}
                        {selectedProject.completedMilestones}/
                        {selectedProject.totalMilestones} milestones)
                      </span>
                      <span className="font-semibold text-[#A9BCE1] tabular-nums">
                        {selectedProject.progress}%
                      </span>
                    </div>
                    <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                      <div
                        className="h-full rounded-full transition-all duration-300"
                        style={{
                          width: `${selectedProject.progress}%`,
                          backgroundColor: selectedProject.color,
                        }}
                      />
                    </div>
                  </div>
                </div>

                {/* Milestones */}
                <div className="flex flex-col gap-2">
                  <h3 className="text-[13px] font-semibold text-white">
                    Milestones
                  </h3>

                  <form
                    onSubmit={handleAddMilestone}
                    className="flex items-center gap-2"
                  >
                    <input
                      type="text"
                      value={newMilestoneTitle}
                      onChange={(e) => setNewMilestoneTitle(e.target.value)}
                      placeholder="Add a milestone…"
                      className="min-w-0 flex-1 rounded-[10px] border border-white/15 bg-[#222834] px-3 py-1.5 text-[12.5px] text-white placeholder:text-white/35 focus:border-white/35 focus:outline-none"
                    />
                    <input
                      type="date"
                      value={newMilestoneDue}
                      onChange={(e) => setNewMilestoneDue(e.target.value)}
                      aria-label="Milestone due date"
                      className="rounded-[10px] border border-white/15 bg-[#222834] px-2.5 py-1.5 text-[12px] text-white focus:border-white/35 focus:outline-none"
                    />
                    <button
                      type="submit"
                      className="cursor-pointer rounded-[10px] border border-white/20 bg-white/10 px-3 py-1.5 text-[12px] font-medium text-white hover:bg-white/20"
                    >
                      Add
                    </button>
                  </form>

                  {milestonesLoading ? (
                    <p className="text-[12px] text-white/50">
                      Loading milestones…
                    </p>
                  ) : milestones.length === 0 ? (
                    <p className="text-[12px] text-white/50">
                      No milestones yet. Add one above to track project phases.
                    </p>
                  ) : (
                    <div className="flex flex-col gap-1.5">
                      {milestones.map((ms, idx) => (
                        <div
                          key={ms.id}
                          className="flex items-center justify-between gap-2 rounded-[10px] border border-white/10 bg-[#222834] px-3 py-2"
                        >
                          <div className="flex min-w-0 flex-1 items-center gap-2.5">
                            <button
                              type="button"
                              onClick={() => handleToggleMilestone(ms)}
                              aria-label="Toggle milestone"
                              className="cursor-pointer text-white/70 hover:text-white"
                            >
                              {ms.completed ? (
                                <CheckCircle2 className="h-4 w-4 text-[#A9BCE1]" />
                              ) : (
                                <Circle className="h-4 w-4 text-white/40" />
                              )}
                            </button>

                            {editingMilestoneId === ms.id ? (
                              <input
                                type="text"
                                autoFocus
                                value={editingMilestoneTitle}
                                onChange={(e) =>
                                  setEditingMilestoneTitle(e.target.value)
                                }
                                onBlur={() => handleSaveMilestoneTitle(ms)}
                                onKeyDown={(e) => {
                                  if (e.key === 'Enter') {
                                    void handleSaveMilestoneTitle(ms);
                                  } else if (e.key === 'Escape') {
                                    setEditingMilestoneId(null);
                                  }
                                }}
                                className="min-w-0 flex-1 rounded bg-black/30 px-2 py-0.5 text-[12.5px] text-white focus:outline-none"
                              />
                            ) : (
                              <button
                                type="button"
                                onClick={() => {
                                  setEditingMilestoneId(ms.id);
                                  setEditingMilestoneTitle(ms.title);
                                }}
                                className={`min-w-0 flex-1 cursor-pointer truncate text-left text-[12.5px] ${
                                  ms.completed
                                    ? 'text-white/45 line-through'
                                    : 'text-white'
                                }`}
                              >
                                {ms.title}
                              </button>
                            )}
                          </div>

                          <div className="flex shrink-0 items-center gap-1">
                            {ms.dueAt && (
                              <span className="mr-1 text-[11px] text-white/50">
                                {ms.dueAt}
                              </span>
                            )}
                            <button
                              type="button"
                              disabled={idx === 0}
                              onClick={() => handleMoveMilestone(idx, -1)}
                              aria-label="Move up"
                              className="cursor-pointer rounded p-1 text-white/50 hover:bg-white/10 hover:text-white disabled:opacity-25"
                            >
                              <ArrowUp className="h-3 w-3" />
                            </button>
                            <button
                              type="button"
                              disabled={idx === milestones.length - 1}
                              onClick={() => handleMoveMilestone(idx, 1)}
                              aria-label="Move down"
                              className="cursor-pointer rounded p-1 text-white/50 hover:bg-white/10 hover:text-white disabled:opacity-25"
                            >
                              <ArrowDown className="h-3 w-3" />
                            </button>
                            <button
                              type="button"
                              onClick={() => handleDeleteMilestone(ms)}
                              aria-label="Delete milestone"
                              className="cursor-pointer rounded p-1 text-red-300/70 hover:bg-red-500/20 hover:text-red-200"
                            >
                              <Trash2 className="h-3 w-3" />
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {/* Linked Tasks */}
                <div className="flex flex-col gap-2">
                  <div className="flex items-center justify-between">
                    <h3 className="text-[13px] font-semibold text-white">
                      Linked Tasks ({linkedTasks.length})
                    </h3>
                    <button
                      type="button"
                      onClick={onOpenTasks}
                      className="cursor-pointer text-[11px] text-white/55 hover:text-white"
                    >
                      Open Tasks →
                    </button>
                  </div>

                  {linkedTasks.length === 0 ? (
                    <p className="text-[12px] text-white/50">
                      No tasks linked to this project yet.
                    </p>
                  ) : (
                    <div className="flex flex-col gap-1.5">
                      {linkedTasks.map((task) => (
                        <button
                          key={task.id}
                          type="button"
                          onClick={() => handleToggleLinkedTask(task)}
                          className="flex cursor-pointer items-center justify-between rounded-[10px] border border-white/10 bg-[#222834] px-3 py-2 text-left transition-colors hover:bg-[#2b3342]"
                        >
                          <div className="flex min-w-0 items-center gap-2">
                            {task.status === 'completed' ? (
                              <CheckCircle2 className="h-4 w-4 shrink-0 text-[#A9BCE1]" />
                            ) : (
                              <Circle className="h-4 w-4 shrink-0 text-white/40" />
                            )}
                            <span
                              className={`truncate text-[12.5px] ${
                                task.status === 'completed'
                                  ? 'text-white/45 line-through'
                                  : 'text-white'
                              }`}
                            >
                              {task.title}
                            </span>
                          </div>
                          <span className="shrink-0 text-[11px] capitalize text-white/55">
                            {task.priority}
                          </span>
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            </>
          )}
        </section>
      </div>

      {modalProject !== null && (
        <ProjectFormModal
          initialProject={modalProject === 'new' ? null : modalProject}
          onClose={() => setModalProject(null)}
          onSave={handleSaveProject}
        />
      )}
    </div>
  );
}
