import type { CalendarEvent } from '../../types/models';
import { formatEventTime, getEventTimingStatus } from '../../utils/dateFormat';
import { DashboardCard } from './DashboardCard';

interface ScheduleCardProps {
  items: CalendarEvent[];
  loading?: boolean;
  onViewComplete?: () => void;
}

export function ScheduleCard({
  items,
  loading,
  onViewComplete,
}: ScheduleCardProps) {
  return (
    <DashboardCard
      title="Today’s Schedule"
      delayIndex={4}
      headerRight={
        <button
          type="button"
          onClick={onViewComplete}
          className="cursor-pointer rounded-[6px] px-1.5 py-0.5 text-[14px] font-medium leading-[24px] text-white/50 transition-all duration-150 hover:bg-white/[0.06] hover:text-white/90 active:scale-[0.97] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45"
        >
          Complete Schedule
        </button>
      }
    >
      <div className="flex h-full flex-col gap-[5px]">
        {loading ? (
          <div className="flex h-full items-center justify-center text-[12px] text-white/50">
            Loading schedule…
          </div>
        ) : items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-[12px] text-white/50">
            No events scheduled for today
          </div>
        ) : (
          items.slice(0, 3).map((event) => {
            const status = getEventTimingStatus(event.startAt);
            return (
              <button
                key={event.id}
                type="button"
                onClick={onViewComplete}
                className="flex flex-1 cursor-pointer items-center justify-between gap-3 rounded-[10px] border border-white/[0.12] bg-[#222834] px-[12px] text-left transition-all duration-150 ease-out hover:border-white/25 hover:bg-[#2b3342] active:scale-[0.99] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45"
                style={{
                  backdropFilter: 'blur(var(--blur-subcard))',
                  WebkitBackdropFilter: 'blur(var(--blur-subcard))',
                }}
              >
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[13px] font-medium text-white">
                    {event.title}
                  </p>
                  <p className="truncate text-[11px] text-white/55">
                    {event.location || event.description || event.eventType}
                  </p>
                </div>
                <span
                  className={`shrink-0 rounded-full px-2 py-0.5 text-[11px] font-medium tabular-nums ${
                    status === 'next'
                      ? 'bg-[#A9BCE1]/20 text-[#A9BCE1]'
                      : 'bg-white/[0.06] text-white/70'
                  }`}
                >
                  {formatEventTime(event.startAt)}
                </span>
              </button>
            );
          })
        )}
      </div>
    </DashboardCard>
  );
}
