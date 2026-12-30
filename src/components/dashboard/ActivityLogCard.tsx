import type { ActivityLogEntry } from '../../types/models';
import { formatRelativeTime } from '../../utils/dateFormat';
import { DashboardCard } from './DashboardCard';

interface ActivityLogCardProps {
  items: ActivityLogEntry[];
  loading?: boolean;
  onViewAll?: () => void;
}

export function ActivityLogCard({
  items,
  loading,
  onViewAll,
}: ActivityLogCardProps) {
  return (
    <DashboardCard
      title="Activity Log"
      delayIndex={5}
      headerRight={
        <button
          type="button"
          onClick={onViewAll}
          className="cursor-pointer rounded-[6px] px-1.5 py-0.5 text-[14px] font-medium leading-[24px] text-white/50 transition-all duration-150 hover:bg-white/[0.06] hover:text-white/90 active:scale-[0.97] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45"
        >
          Complete Schedule
        </button>
      }
    >
      <div className="flex h-full flex-col gap-[5px]">
        {loading ? (
          <div className="flex h-full items-center justify-center text-[12px] text-white/50">
            Loading activity…
          </div>
        ) : items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-[12px] text-white/50">
            No recent activity
          </div>
        ) : (
          items.slice(0, 3).map((entry) => (
            <button
              key={entry.id}
              type="button"
              onClick={onViewAll}
              className="flex flex-1 cursor-pointer items-center justify-between gap-2 rounded-[10px] border border-white/[0.12] bg-[#222834] px-[12px] text-left transition-all duration-150 ease-out hover:border-white/25 hover:bg-[#2b3342] active:scale-[0.99] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45"
              style={{
                backdropFilter: 'blur(var(--blur-subcard))',
                WebkitBackdropFilter: 'blur(var(--blur-subcard))',
              }}
            >
              <div className="min-w-0 flex-1">
                <p className="truncate text-[13px] font-medium text-white">
                  {entry.entityTitle}
                </p>
                <p className="truncate text-[11px] text-white/55">
                  {entry.action} • {entry.entityType}
                </p>
              </div>
              <span className="shrink-0 text-[11px] font-medium text-white/55">
                {formatRelativeTime(entry.createdAt)}
              </span>
            </button>
          ))
        )}
      </div>
    </DashboardCard>
  );
}
