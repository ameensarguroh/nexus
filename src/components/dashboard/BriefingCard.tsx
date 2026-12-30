import { DashboardCard } from './DashboardCard';

interface BriefingCardProps {
  paragraphs: string[];
}

export function BriefingCard({ paragraphs }: BriefingCardProps) {
  return (
    <DashboardCard title="Nexus Briefing" delayIndex={1}>
      <div className="nexus-scroll flex h-full flex-col gap-[10px] overflow-y-auto px-[6px] py-[4px]">
        {paragraphs.map((paragraph, index) => (
          <p
            key={index}
            className="text-[13px] font-normal leading-[1.55] tracking-[-0.01em] text-white/85"
          >
            {paragraph}
          </p>
        ))}
      </div>
    </DashboardCard>
  );
}
