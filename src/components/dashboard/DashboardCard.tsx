import type { ReactNode } from 'react';
import { motion } from 'motion/react';

interface DashboardCardProps {
  title: string;
  headerCenter?: ReactNode;
  headerRight?: ReactNode;
  headerHeight?: 'sm' | 'md';
  children: ReactNode;
  delayIndex?: number;
}

export function DashboardCard({
  title,
  headerCenter,
  headerRight,
  headerHeight = 'sm',
  children,
  delayIndex = 0,
}: DashboardCardProps) {
  return (
    <motion.section
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.25, delay: delayIndex * 0.04, ease: 'easeOut' }}
      className="flex h-full min-h-0 w-full flex-col overflow-hidden rounded-[25px]"
      style={{
        background: 'var(--bg-card)',
        border: 'var(--border-card)',
        backdropFilter: 'blur(var(--blur-card))',
        WebkitBackdropFilter: 'blur(var(--blur-card))',
      }}
    >
      {/* Card Header */}
      <div
        className={`flex w-full shrink-0 items-center justify-between gap-[10px] px-[15px] ${
          headerHeight === 'md' ? 'h-[42px]' : 'h-[38px]'
        }`}
        style={{
          background: 'var(--bg-card-header)',
          backdropFilter: 'blur(var(--blur-header))',
          WebkitBackdropFilter: 'blur(var(--blur-header))',
        }}
      >
        <h2 className="shrink-0 text-[14px] font-medium leading-[28px] text-white">
          {title}
        </h2>

        {headerCenter && <div className="flex items-center">{headerCenter}</div>}

        {headerRight && (
          <div className="flex shrink-0 items-center">{headerRight}</div>
        )}
      </div>

      {/* Card Body */}
      <div className="flex min-h-0 flex-1 flex-col p-[10px]">{children}</div>
    </motion.section>
  );
}
