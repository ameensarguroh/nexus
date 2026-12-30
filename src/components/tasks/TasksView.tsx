import { useMemo, useState } from 'react';
import {
  CheckCircle2,
  Circle,
  Clock,
  Edit3,
  FolderKanban,
  Plus,
  Search,
  SquareCheck,
  Trash2,
} from 'lucide-react';
import { useProjects } from '../../hooks/useProjects';
import { useTasks } from '../../hooks/useTasks';
import { getErrorMessage } from '../../services/api';
import type {
  CreateTaskInput,
  PriorityLevel,
  Task,
  UpdateTaskInput,
  WorkStatus,
} from '../../types/models';
import { formatDueLabel } from '../../utils/dateFormat';
import { TaskFormModal } from './TaskFormModal';

interface TasksViewProps {
  onDataChanged: () => Promise<void>;
  onNotify: (msg: string) => void;
}

type TaskFilter = 'all' | 'today' | 'upcoming' | 'overdue' | 'completed';
type TaskSort = 'due' | 'priority' | 'created';

const PRIORITY_WEIGHT: Record<PriorityLevel, number> = {
  high: 3,
  normal: 2,
  low: 1,
};

function isSameLocalDay(a: Date, b: Date): boolean {
  return (
    a.getFullYear() === b.getFullYear() &&
    a.getMonth() === b.getMonth() &&
    a.getDate() === b.getDate()
  );
}

export function TasksView({ onDataChanged, onNotify }: TasksViewProps) {
  const {
    tasks,
    loading,
    error,
    createTask,
    updateTask,
    deleteTask,
    toggleTaskStatus,
  } = useTasks();
  const { projects, refresh: refreshProjects } = useProjects();

  const [filter, setFilter] = useState<TaskFilter>('all');
  const [sortBy, setSortBy] = useState<TaskSort>('due');
  const [search, setSearch] = useState('');
  const [modalTask, setModalTask] = useState<Task | null | 'new'>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const filteredTasks = useMemo(() => {
    const now = new Date();
    const startOfToday = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate()
    );
    const q = search.trim().toLowerCase();

    return tasks
      .filter((t) => {
        if (q) {
          const matches =
            t.title.toLowerCase().includes(q) ||
            t.description.toLowerCase().includes(q) ||
            t.category.toLowerCase().includes(q) ||
            (t.projectName?.toLowerCase().includes(q) ?? false);
          if (!matches) return false;
        }

        if (filter === 'completed') return t.status === 'completed';
        if (filter === 'all') return true;

        // Today / Upcoming / Overdue apply to non-completed tasks
        if (t.status === 'completed') return false;
        if (!t.dueAt) return filter === 'upcoming';

        const due = new Date(t.dueAt);
        if (Number.isNaN(due.getTime())) return false;

        if (filter === 'today') return isSameLocalDay(due, now);
        if (filter === 'overdue') return due.getTime() < startOfToday.getTime();
        if (filter === 'upcoming') {
          return due.getTime() >= startOfToday.getTime();
        }
        return true;
      })
      .sort((a, b) => {
        if (sortBy === 'priority') {
          return PRIORITY_WEIGHT[b.priority] - PRIORITY_WEIGHT[a.priority];
        }
        if (sortBy === 'created') {
          return b.createdAt.localeCompare(a.createdAt);
        }
        // Sort by due date (active first, then earliest due date)
        if (a.status === 'completed' && b.status !== 'completed') return 1;
        if (a.status !== 'completed' && b.status === 'completed') return -1;
        if (!a.dueAt && !b.dueAt) return b.updatedAt.localeCompare(a.updatedAt);
        if (!a.dueAt) return 1;
        if (!b.dueAt) return -1;
        return a.dueAt.localeCompare(b.dueAt);
      });
  }, [tasks, filter, sortBy, search]);

  const handleSaveTask = async (
    payload: CreateTaskInput | UpdateTaskInput
  ) => {
    if ('id' in payload) {
      await updateTask(payload);
      onNotify(`Updated "${payload.title ?? 'task'}"`);
    } else {
      const created = await createTask(payload);
      onNotify(`Created "${created.title}"`);
    }
    await Promise.all([refreshProjects(), onDataChanged()]);
  };

  const handleToggle = async (task: Task) => {
    try {
      const updated = await toggleTaskStatus(task);
      await Promise.all([refreshProjects(), onDataChanged()]);
      onNotify(
        updated.status === 'completed'
          ? `Completed "${task.title}"`
          : `Reopened "${task.title}"`
      );
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleStatusChange = async (task: Task, status: WorkStatus) => {
    try {
      await updateTask({ id: task.id, status });
      await Promise.all([refreshProjects(), onDataChanged()]);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleDelete = async (task: Task) => {
    try {
      await deleteTask(task.id);
      setConfirmDeleteId(null);
      await Promise.all([refreshProjects(), onDataChanged()]);
      onNotify(`Deleted "${task.title}"`);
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
            [
              { id: 'all', label: 'All' },
              { id: 'today', label: 'Today' },
              { id: 'upcoming', label: 'Upcoming' },
              { id: 'overdue', label: 'Overdue' },
              { id: 'completed', label: 'Completed' },
            ] as const
          ).map((tab) => {
            const active = filter === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => setFilter(tab.id)}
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
                {tab.label}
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
              placeholder="Search tasks…"
              className="w-[140px] bg-transparent text-[12px] text-white placeholder:text-white/40 focus:outline-none"
            />
          </div>

          <select
            aria-label="Sort tasks"
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value as TaskSort)}
            className="cursor-pointer rounded-full border border-white/15 bg-[#222834] px-3 py-1 text-[12px] text-white focus:outline-none"
          >
            <option value="due">Sort: Due Date</option>
            <option value="priority">Sort: Priority</option>
            <option value="created">Sort: Created</option>
          </select>

          <button
            type="button"
            onClick={() => setModalTask('new')}
            className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/25 bg-white/15 px-3.5 py-1 text-[12px] font-medium text-white transition-all duration-150 hover:bg-white/25 active:scale-[0.97]"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>New Task</span>
          </button>
        </div>
      </div>

      {/* Tasks List Card */}
      <section
        className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-[25px]"
        style={{
          background: 'var(--bg-card)',
          border: 'var(--border-card)',
          backdropFilter: 'blur(var(--blur-card))',
          WebkitBackdropFilter: 'blur(var(--blur-card))',
        }}
      >
        <div
          className="flex h-[38px] shrink-0 items-center justify-between px-[16px]"
          style={{ background: 'var(--bg-card-header)' }}
        >
          <span className="text-[14px] font-medium text-white">Tasks</span>
          <span className="text-[12px] text-white/55 tabular-nums">
            {filteredTasks.length}
          </span>
        </div>

        <div className="nexus-scroll flex flex-1 flex-col gap-[8px] overflow-y-auto p-[12px]">
          {loading ? (
            <div className="flex flex-1 items-center justify-center text-[13px] text-white/50">
              Loading tasks…
            </div>
          ) : error ? (
            <div className="flex flex-1 items-center justify-center text-[13px] text-red-300">
              {error}
            </div>
          ) : filteredTasks.length === 0 ? (
            <div className="flex flex-1 flex-col items-center justify-center gap-2 text-center text-[13px] text-white/55">
              <SquareCheck className="h-7 w-7 text-white/30" />
              <span>No tasks match this view.</span>
            </div>
          ) : (
            filteredTasks.map((task) => {
              const dueLabel = formatDueLabel(task.dueAt);
              const isOverdue =
                task.status !== 'completed' && dueLabel === 'Overdue';

              return (
                <div
                  key={task.id}
                  className="flex items-center justify-between gap-3 rounded-[14px] border border-white/15 bg-[#222834] px-[14px] py-[10px] transition-all duration-150 hover:border-white/30 hover:bg-[#272f3d]"
                >
                  <div className="flex min-w-0 flex-1 items-start gap-3">
                    <button
                      type="button"
                      onClick={() => handleToggle(task)}
                      aria-label="Toggle task completion"
                      className="mt-0.5 cursor-pointer text-white/70 transition-transform hover:scale-105 hover:text-white"
                    >
                      {task.status === 'completed' ? (
                        <CheckCircle2 className="h-[18px] w-[18px] text-[#A9BCE1]" />
                      ) : task.status === 'in_progress' ? (
                        <Clock className="h-[18px] w-[18px] text-[#FFDA66]" />
                      ) : (
                        <Circle className="h-[18px] w-[18px] text-white/45" />
                      )}
                    </button>

                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span
                          className={`text-[13.5px] font-medium ${
                            task.status === 'completed'
                              ? 'text-white/45 line-through'
                              : 'text-white'
                          }`}
                        >
                          {task.title}
                        </span>

                        {task.projectName && (
                          <span className="flex items-center gap-1 rounded-full bg-white/[0.08] px-2 py-0.5 text-[10.5px] text-[#A9BCE1]">
                            <FolderKanban className="h-3 w-3" />
                            {task.projectName}
                          </span>
                        )}

                        <span className="rounded-full bg-white/[0.06] px-2 py-0.5 text-[10.5px] text-white/65">
                          {task.category}
                        </span>
                      </div>

                      {task.description && (
                        <p className="mt-0.5 truncate text-[12px] text-white/55">
                          {task.description}
                        </p>
                      )}
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-2">
                    <span
                      className={`text-[11px] font-medium ${
                        isOverdue ? 'text-red-300' : 'text-white/60'
                      }`}
                    >
                      {dueLabel}
                    </span>

                    <span
                      className={`rounded-full px-2 py-0.5 text-[10.5px] font-medium capitalize ${
                        task.priority === 'high'
                          ? 'bg-[#FFDA66]/15 text-[#FFDA66]'
                          : task.priority === 'normal'
                          ? 'bg-[#A9BCE1]/15 text-[#A9BCE1]'
                          : 'bg-white/[0.06] text-white/55'
                      }`}
                    >
                      {task.priority}
                    </span>

                    <select
                      aria-label={`Status for ${task.title}`}
                      value={task.status}
                      onChange={(e) =>
                        handleStatusChange(task, e.target.value as WorkStatus)
                      }
                      className="cursor-pointer rounded-full border border-white/15 bg-[#141B25] px-2.5 py-0.5 text-[11px] text-white/85 focus:outline-none"
                    >
                      <option value="pending">Pending</option>
                      <option value="in_progress">In Progress</option>
                      <option value="completed">Completed</option>
                    </select>

                    <button
                      type="button"
                      onClick={() => setModalTask(task)}
                      aria-label="Edit task"
                      className="cursor-pointer rounded-full p-1.5 text-white/55 transition-colors hover:bg-white/10 hover:text-white"
                    >
                      <Edit3 className="h-3.5 w-3.5" />
                    </button>

                    {confirmDeleteId === task.id ? (
                      <div className="flex items-center gap-1">
                        <button
                          type="button"
                          onClick={() => handleDelete(task)}
                          className="cursor-pointer rounded-full bg-red-500/80 px-2 py-0.5 text-[10.5px] font-medium text-white hover:bg-red-500"
                        >
                          Confirm
                        </button>
                        <button
                          type="button"
                          onClick={() => setConfirmDeleteId(null)}
                          className="cursor-pointer rounded-full bg-white/10 px-2 py-0.5 text-[10.5px] text-white/80 hover:bg-white/20"
                        >
                          Cancel
                        </button>
                      </div>
                    ) : (
                      <button
                        type="button"
                        onClick={() => setConfirmDeleteId(task.id)}
                        aria-label="Delete task"
                        className="cursor-pointer rounded-full p-1.5 text-red-300/70 transition-colors hover:bg-red-500/20 hover:text-red-200"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    )}
                  </div>
                </div>
              );
            })
          )}
        </div>
      </section>

      {modalTask !== null && (
        <TaskFormModal
          initialTask={modalTask === 'new' ? null : modalTask}
          projects={projects}
          onClose={() => setModalTask(null)}
          onSave={handleSaveTask}
        />
      )}
    </div>
  );
}
