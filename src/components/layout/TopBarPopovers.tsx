import { useEffect, useMemo, useState } from 'react';
import { ChevronLeft, ChevronRight, Clock, Globe2 } from 'lucide-react';
import { motion } from 'motion/react';

interface TimezoneEntry {
  label: string;
  city: string;
  zone: string;
  badge: string;
  flag: string;
}

const WORLD_TIMEZONES: TimezoneEntry[] = [
  { label: 'UAE', city: 'Dubai', zone: 'Asia/Dubai', badge: 'GST', flag: 'AE' },
  { label: 'India', city: 'Mumbai / Delhi', zone: 'Asia/Kolkata', badge: 'IST', flag: 'IN' },
  { label: 'Armenia', city: 'Yerevan', zone: 'Asia/Yerevan', badge: 'AMT', flag: 'AM' },
  { label: 'United Kingdom', city: 'London', zone: 'Europe/London', badge: 'UK', flag: 'GB' },
  { label: 'United States', city: 'New York', zone: 'America/New_York', badge: 'US-ET', flag: 'US' },
];

export function WorldClockPopover() {
  const [tick, setTick] = useState<Date>(() => new Date());

  useEffect(() => {
    const timer = window.setInterval(() => setTick(new Date()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  return (
    <motion.div
      initial={{ opacity: 0, y: -6, scale: 0.98 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={{ opacity: 0, y: -6, scale: 0.98 }}
      transition={{ duration: 0.16, ease: 'easeOut' }}
      className="absolute top-[40px] right-0 z-50 w-[330px] rounded-[20px] p-3.5 shadow-2xl"
      style={{
        background: 'rgba(16, 22, 31, 0.96)',
        border: '1px solid rgba(255, 255, 255, 0.16)',
        backdropFilter: 'blur(18px)',
        WebkitBackdropFilter: 'blur(18px)',
      }}
    >
      <div className="mb-2.5 flex items-center justify-between">
        <div className="flex items-center gap-2">
          <Globe2 className="h-4 w-4 text-[#A9BCE1]" />
          <span className="text-[13px] font-semibold text-white">World Clock</span>
        </div>
        <span className="inline-flex items-center gap-1 rounded-full border border-white/12 bg-white/[0.06] px-2 py-0.5 text-[10px] text-white/65">
          <Clock className="h-2.5 w-2.5" />
          Live
        </span>
      </div>

      <div className="space-y-1.5">
        {WORLD_TIMEZONES.map((tz) => {
          const timeStr = tick.toLocaleTimeString('en-US', {
            timeZone: tz.zone,
            hour: '2-digit',
            minute: '2-digit',
            second: '2-digit',
            hour12: true,
          });
          const dayStr = tick.toLocaleDateString('en-US', {
            timeZone: tz.zone,
            weekday: 'short',
            month: 'short',
            day: 'numeric',
          });
          const offsetStr =
            new Intl.DateTimeFormat('en-US', {
              timeZone: tz.zone,
              timeZoneName: 'shortOffset',
            })
              .formatToParts(tick)
              .find((p) => p.type === 'timeZoneName')?.value ?? tz.badge;

          return (
            <div
              key={tz.zone}
              className="flex items-center justify-between rounded-[12px] border border-white/8 bg-white/[0.04] px-3 py-2"
            >
              <div className="min-w-0">
                <div className="flex items-center gap-1.5">
                  <span className="rounded bg-[#A9BCE1]/15 px-1.5 py-0.5 text-[9.5px] font-semibold text-[#A9BCE1]">
                    {tz.flag}
                  </span>
                  <span className="truncate text-[12.5px] font-semibold text-white">
                    {tz.label}
                  </span>
                  <span className="text-[10px] text-white/45">({offsetStr})</span>
                </div>
                <p className="mt-0.5 text-[10.5px] text-white/50">
                  {tz.city} • {dayStr}
                </p>
              </div>
              <span className="shrink-0 text-[13.5px] font-semibold tabular-nums text-white">
                {timeStr}
              </span>
            </div>
          );
        })}
      </div>
    </motion.div>
  );
}

const WEEKDAYS = ['Su', 'Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa'];

export function MiniCalendarPopover() {
  const today = useMemo(() => new Date(), []);
  const [viewYear, setViewYear] = useState(today.getFullYear());
  const [viewMonth, setViewMonth] = useState(today.getMonth());

  const monthLabel = new Date(viewYear, viewMonth, 1).toLocaleDateString('en-US', {
    month: 'long',
    year: 'numeric',
  });

  const cells = useMemo(() => {
    const firstDay = new Date(viewYear, viewMonth, 1).getDay();
    const daysInMonth = new Date(viewYear, viewMonth + 1, 0).getDate();
    const daysInPrev = new Date(viewYear, viewMonth, 0).getDate();
    const list: { day: number; inMonth: boolean; isToday: boolean; key: string }[] = [];

    for (let i = firstDay - 1; i >= 0; i--) {
      const d = daysInPrev - i;
      list.push({ day: d, inMonth: false, isToday: false, key: `p-${d}` });
    }
    for (let d = 1; d <= daysInMonth; d++) {
      const isToday =
        d === today.getDate() &&
        viewMonth === today.getMonth() &&
        viewYear === today.getFullYear();
      list.push({ day: d, inMonth: true, isToday, key: `c-${d}` });
    }
    const remaining = (7 - (list.length % 7)) % 7;
    for (let d = 1; d <= remaining; d++) {
      list.push({ day: d, inMonth: false, isToday: false, key: `n-${d}` });
    }
    return list;
  }, [viewYear, viewMonth, today]);

  const goPrev = () => {
    if (viewMonth === 0) {
      setViewMonth(11);
      setViewYear((y) => y - 1);
    } else {
      setViewMonth((m) => m - 1);
    }
  };

  const goNext = () => {
    if (viewMonth === 11) {
      setViewMonth(0);
      setViewYear((y) => y + 1);
    } else {
      setViewMonth((m) => m + 1);
    }
  };

  const goToday = () => {
    setViewYear(today.getFullYear());
    setViewMonth(today.getMonth());
  };

  const isViewingCurrentMonth =
    viewYear === today.getFullYear() && viewMonth === today.getMonth();

  return (
    <motion.div
      initial={{ opacity: 0, y: -6, scale: 0.98 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={{ opacity: 0, y: -6, scale: 0.98 }}
      transition={{ duration: 0.16, ease: 'easeOut' }}
      className="absolute top-[40px] right-0 z-50 w-[300px] rounded-[20px] p-3.5 shadow-2xl"
      style={{
        background: 'rgba(16, 22, 31, 0.96)',
        border: '1px solid rgba(255, 255, 255, 0.16)',
        backdropFilter: 'blur(18px)',
        WebkitBackdropFilter: 'blur(18px)',
      }}
    >
      <div className="mb-3 flex items-center justify-between">
        <button
          type="button"
          onClick={goPrev}
          aria-label="Previous month"
          className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full border border-white/12 bg-white/[0.06] text-white/80 hover:bg-white/15 hover:text-white"
        >
          <ChevronLeft className="h-4 w-4" />
        </button>
        <span className="text-[13.5px] font-semibold text-white">{monthLabel}</span>
        <button
          type="button"
          onClick={goNext}
          aria-label="Next month"
          className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full border border-white/12 bg-white/[0.06] text-white/80 hover:bg-white/15 hover:text-white"
        >
          <ChevronRight className="h-4 w-4" />
        </button>
      </div>

      <div className="mb-1.5 grid grid-cols-7 gap-1 text-center text-[10.5px] font-semibold text-white/45">
        {WEEKDAYS.map((w) => (
          <span key={w}>{w}</span>
        ))}
      </div>

      <div className="grid grid-cols-7 gap-1 text-center text-[12px]">
        {cells.map((cell) => (
          <div
            key={cell.key}
            className={`flex h-8 items-center justify-center rounded-full tabular-nums transition ${
              cell.isToday
                ? 'bg-[#A9BCE1] font-bold text-[#0F172A] shadow-sm'
                : cell.inMonth
                ? 'text-white/85 hover:bg-white/10'
                : 'text-white/25'
            }`}
          >
            {cell.day}
          </div>
        ))}
      </div>

      {!isViewingCurrentMonth && (
        <div className="mt-3 flex justify-center border-t border-white/10 pt-2.5">
          <button
            type="button"
            onClick={goToday}
            className="cursor-pointer rounded-full border border-[#A9BCE1]/35 bg-[#A9BCE1]/15 px-3 py-1 text-[11px] font-medium text-[#A9BCE1] hover:bg-[#A9BCE1]/25 hover:text-white"
          >
            Jump to Today
          </button>
        </div>
      )}
    </motion.div>
  );
}
