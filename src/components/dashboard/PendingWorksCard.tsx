import type { Task } from '../../types/models';
import { formatDueLabel, isDueTodayOrOverdue } from '../../utils/dateFormat';
import { DashboardCard } from './DashboardCard';

interface PendingWorksCardProps {
  totalCount: number;
  items: Task[];
  loading?: boolean;
  onSelectTask?: (task: Task) => void;
}

export function PendingWorksCard({
  totalCount,
  items,
  loading,
  onSelectTask,
}: PendingWorksCardProps) {
  return (
    <DashboardCard
      title="Pending Works"
      delayIndex={3}
      headerRight={
        <span className="text-[14px] font-medium leading-[28px] text-white tabular-nums">
          {totalCount}
        </span>
      }
    >
      <div className="flex h-full flex-col gap-[5px]">
        {loading ? (
          <div className="flex h-full items-center justify-center text-[12px] text-white/50">
            Loading pending works…
          </div>
        ) : items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-[12px] text-white/50">
            No pending works
          </div>
        ) : (
          items.slice(0, 3).map((item) => {
            const urgent =
              item.priority === 'high' || isDueTodayOrOverdue(item.dueAt);
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => onSelectTask?.(item)}
                className="flex flex-1 cursor-pointer items-center justify-between gap-2 rounded-[10px] border border-white/[0.12] bg-[#222834] px-[12px] text-left transition-all duration-150 ease-out hover:border-white/25 hover:bg-[#2b3342] active:scale-[0.99] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45"
                style={{
                  backdropFilter: 'blur(var(--blur-subcard))',
                  WebkitBackdropFilter: 'blur(var(--blur-subcard))',
                }}
              >
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[13px] font-medium text-white">
                    {item.title}
                  </p>
                  <p className="truncate text-[11px] text-white/55">
                    {item.projectName ?? item.category}
                  </p>
                </div>
                <span
                  className={`shrink-0 text-[11px] font-medium ${
                    urgent ? 'text-[#FFDA66]' : 'text-white/60'
                  }`}
                >
                  {formatDueLabel(item.dueAt)}
                </span>
              </button>
            );
          })
        )}
      </div>
    </DashboardCard>
  );
}
