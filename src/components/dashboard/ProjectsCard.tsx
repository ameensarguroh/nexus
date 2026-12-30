import { useState } from 'react';
import type { Project } from '../../types/models';
import { DashboardCard } from './DashboardCard';

interface ProjectsCardProps {
  projects: Project[];
  loading?: boolean;
  onViewAll?: () => void;
}

export function ProjectsCard({
  projects,
  loading,
  onViewAll,
}: ProjectsCardProps) {
  const [filter, setFilter] = useState<'completed' | 'pending'>('completed');

  const visibleProjects = projects
    .filter((p) => {
      if (p.archived) return false;
      return filter === 'completed'
        ? p.status === 'Completed'
        : p.status !== 'Completed';
    })
    .slice(0, 4);

  return (
    <DashboardCard
      title="Projects"
      headerHeight="md"
      delayIndex={7}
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
          Loading projects…
        </div>
      ) : visibleProjects.length === 0 ? (
        <div className="flex h-full items-center justify-center text-[12px] text-white/50">
          No {filter} projects
        </div>
      ) : (
        <div className="grid h-full grid-cols-2 grid-rows-2 gap-[10px]">
          {visibleProjects.map((project) => (
            <button
              key={project.id}
              type="button"
              onClick={onViewAll}
              className="flex cursor-pointer flex-col justify-between rounded-[20px] border border-white/40 bg-[#222834] px-[14px] py-[11px] text-left transition-all duration-150 ease-out hover:border-white/60 hover:bg-[#2b3342] active:scale-[0.985] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/50"
            >
              <div className="flex items-center justify-between gap-2">
                <span className="truncate text-[13px] font-medium text-white">
                  {project.name}
                </span>
                <span className="shrink-0 text-[11px] font-semibold text-[#A9BCE1] tabular-nums">
                  {project.progress}%
                </span>
              </div>

              <div className="flex flex-col gap-1.5">
                <div className="h-[3px] w-full overflow-hidden rounded-full bg-white/10">
                  <div
                    className="h-full rounded-full bg-[#A9BCE1] transition-all duration-300"
                    style={{ width: `${project.progress}%` }}
                  />
                </div>
                <span className="truncate text-[11px] text-white/55">
                  {project.phase}
                </span>
              </div>
            </button>
          ))}
        </div>
      )}
    </DashboardCard>
  );
}
