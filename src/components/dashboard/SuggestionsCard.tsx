import { ArrowUpRight } from 'lucide-react';
import type { DeterministicSuggestion } from '../../utils/dashboardInsights';
import { DashboardCard } from './DashboardCard';

interface SuggestionsCardProps {
  items: DeterministicSuggestion[];
  loading?: boolean;
  onAction?: (item: DeterministicSuggestion) => void;
}

export function SuggestionsCard({
  items,
  loading,
  onAction,
}: SuggestionsCardProps) {
  return (
    <DashboardCard title="Nexus’ Suggestions" delayIndex={2}>
      <div className="nexus-scroll flex h-full flex-col justify-between gap-[6px] overflow-y-auto">
        {loading ? (
          <div className="flex h-full items-center justify-center text-[12.5px] text-white/50">
            Analyzing your tasks and schedule…
          </div>
        ) : items.length === 0 ? (
          <div className="flex h-full items-center justify-center text-[12.5px] text-white/50">
            No suggestions right now — everything is up to date.
          </div>
        ) : (
          items.map((item) => (
            <div
              key={item.id}
              onClick={() => onAction?.(item)}
              role="button"
              tabIndex={0}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  onAction?.(item);
                }
              }}
              className="group flex cursor-pointer items-center justify-between gap-3 rounded-[10px] border border-white/[0.12] bg-[#222834]/65 px-[12px] py-[8px] transition-all duration-150 ease-out hover:border-white/25 hover:bg-[#2a3140]/85 active:scale-[0.992] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45"
            >
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span
                    className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                      item.priority === 'high' ? 'bg-[#FFDA66]' : 'bg-[#A9BCE1]'
                    }`}
                  />
                  <p className="truncate text-[13px] font-medium text-white">
                    {item.title}
                  </p>
                </div>
                <p className="mt-[2px] truncate pl-3.5 text-[12px] text-white/60">
                  {item.detail}
                </p>
              </div>

              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onAction?.(item);
                }}
                className="flex shrink-0 cursor-pointer items-center gap-1 rounded-full border border-white/15 bg-white/[0.07] px-2.5 py-1 text-[11px] font-medium text-white/90 transition-all duration-150 hover:border-white/30 hover:bg-white/[0.16] active:scale-[0.96] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45"
              >
                <span>{item.actionLabel}</span>
                <ArrowUpRight className="h-3 w-3 text-white/60 transition-transform duration-150 group-hover:translate-x-0.5 group-hover:-translate-y-0.5" />
              </button>
            </div>
          ))
        )}
      </div>
    </DashboardCard>
  );
}
