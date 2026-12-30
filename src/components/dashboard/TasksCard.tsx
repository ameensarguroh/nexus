import { useState } from 'react';
import { CheckCircle2, Circle } from 'lucide-react';
import type { Task } from '../../types/models';
import { formatDueLabel } from '../../utils/dateFormat';
import { DashboardCard } from './DashboardCard';

interface TasksCardProps {
  tasks: Task[];
  loading?: boolean;
  onToggleTask?: (task: Task) => void;
  onViewAll?: () => void;
}

export function TasksCard({
  tasks,
  loading,
  onToggleTask,
  onViewAll,
}: TasksCardProps) {
  const [filter, setFilter] = useState<'completed' | 'pending'>('completed');

  const visibleTasks = tasks
    .filter((t) =>
      filter === 'completed'
        ? t.status === 'completed'
        : t.status !== 'completed'
    )
    .slice(0, 4);

  return (
    <DashboardCard
      title="Your Tasks"
      headerHeight="md"
      delayIndex={6}
      headerCenter={
        <div className="flex h-[32px] w-[205px] items-center gap-[4px] p-[2px]">
          {(['completed', 'pending'] as const).map((tab) => {
            const active = filter === tab;
            return (
              <button
                key={tab}
                type="button"
                onClick={() => setFilter(tab)}
                className={`flex h-[28px] flex-1 cursor-pointer items-center justify-center rounded-full px-[6px] py-[3px] text-[13.33px] font-medium leading-[18px] tracking-[-0.08px] text-white transition-all duration-150 ease-out active:scale-[0.97] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45 ${
                  active ? '' : 'text-white/75 hover:bg-white/[0.08] hover:text-white'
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
                {tab === 'completed' ? 'Completed' : 'Pending'}
              </button>
            );
          })}
        </div>
      }
      headerRight={
        <button
          type="button"
          onClick={onViewAll}
          className="cursor-pointer rounded-[6px] px-1.5 py-0.5 text-[10px] font-medium leading-[18px] text-white/50 transition-all duration-150 hover:bg-white/[0.06] hover:text-white/90 active:scale-[0.97] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45"
        >
          View All →
        </button>
      }
    >
      {loading ? (
        <div className="flex h-full items-center justify-center text-[12px] text-white/50">
          Loading tasks…
        </div>
      ) : visibleTasks.length === 0 ? (
        <div className="flex h-full items-center justify-center text-[12px] text-white/50">
          No {filter} tasks
        </div>
      ) : (
        <div className="grid h-full grid-cols-2 grid-rows-2 gap-[10px]">
          {visibleTasks.map((task) => (
            <button
              key={task.id}
              type="button"
              onClick={() => onToggleTask?.(task)}
              title={
                task.status === 'completed'
                  ? 'Click to reopen task'
                  : 'Click to complete task'
              }
              className="flex cursor-pointer flex-col justify-between rounded-[20px] border border-white/40 bg-[#222834] px-[14px] py-[11px] text-left transition-all duration-150 ease-out hover:border-white/60 hover:bg-[#2b3342] active:scale-[0.985] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/50"
            >
              <div className="flex items-start justify-between gap-2">
                <span className="truncate text-[13px] font-medium text-white">
                  {task.title}
                </span>
                {task.status === 'completed' ? (
                  <CheckCircle2 className="h-4 w-4 shrink-0 text-[#A9BCE1]" />
                ) : (
                  <Circle className="h-4 w-4 shrink-0 text-white/40" />
                )}
              </div>
              <div className="flex items-center justify-between text-[11px] text-white/55">
                <span className="truncate">{task.projectName ?? task.category}</span>
                <span className="shrink-0">
                  {task.status === 'completed'
                    ? 'Done'
                    : formatDueLabel(task.dueAt)}
                </span>
              </div>
            </button>
          ))}
        </div>
      )}
    </DashboardCard>
  );
}
