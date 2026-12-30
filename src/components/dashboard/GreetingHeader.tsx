import { useEffect, useState } from 'react';
import { motion } from 'motion/react';
import type { WeatherSummary } from '../../types/dashboard';
import { getGreetingPeriod, getTimeBasedGreeting } from '../../utils/greeting';
import { PrayerAndWeatherWidgets } from './PrayerAndWeatherWidgets';

interface GreetingHeaderProps {
  userName: string;
  summaryCounts: {
    deadlines: number;
    keyTasks: number;
    meetings: number;
  };
  tomorrowCounts?: {
    deadlines: number;
    keyTasks: number;
    meetings: number;
  };
  weather: WeatherSummary;
}

export function GreetingHeader({
  userName,
  summaryCounts,
  tomorrowCounts,
  weather,
}: GreetingHeaderProps) {
  const [greeting, setGreeting] = useState(() => getTimeBasedGreeting());
  const [period, setPeriod] = useState(() => getGreetingPeriod());

  useEffect(() => {
    const syncGreeting = () => {
      const next = getTimeBasedGreeting();
      const nextPeriod = getGreetingPeriod();
      setGreeting((prev) => (prev === next ? prev : next));
      setPeriod((prev) => (prev === nextPeriod ? prev : nextPeriod));
    };
    syncGreeting();
    const timer = window.setInterval(syncGreeting, 30_000);
    return () => window.clearInterval(timer);
  }, []);

  const isNight = period === 'night' && Boolean(tomorrowCounts);
  const activeCounts = isNight && tomorrowCounts ? tomorrowCounts : summaryCounts;

  return (
    <motion.div
      initial={{ opacity: 0, y: 4 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.25, ease: 'easeOut' }}
      className="flex w-full shrink-0 items-center justify-between gap-6"
    >
      {/* Greeting & Daily Overview */}
      <div className="flex flex-col gap-[12px]">
        <h1 className="text-[32px] font-semibold leading-none tracking-[-0.23px] text-white">
          {greeting}, {userName}!
        </h1>
        <p className="text-[22px] font-semibold leading-none tracking-[-0.23px] text-white/95 xl:text-[24px]">
          {isNight ? (
            <>
              Tomorrow you have {activeCounts.deadlines}{' '}
              {activeCounts.deadlines === 1 ? 'deadline' : 'deadlines'},{' '}
              {activeCounts.keyTasks}{' '}
              {activeCounts.keyTasks === 1 ? 'task' : 'tasks'}, and{' '}
              {activeCounts.meetings}{' '}
              {activeCounts.meetings === 1 ? 'meeting' : 'meetings'}. Here&apos;s what to prepare.
            </>
          ) : (
            <>
              You have {activeCounts.deadlines}{' '}
              {activeCounts.deadlines === 1 ? 'deadline' : 'deadlines'},{' '}
              {activeCounts.keyTasks}{' '}
              {activeCounts.keyTasks === 1 ? 'pending task' : 'pending tasks'}, and{' '}
              {activeCounts.meetings}{' '}
              {activeCounts.meetings === 1 ? 'meeting' : 'meetings'} today.
            </>
          )}
        </p>
      </div>

      {/* Upcoming Namaz & Adhkar (Left) + Live Weather Pill (Right) */}
      <PrayerAndWeatherWidgets fallbackTempC={weather.temperatureC} />
    </motion.div>
  );
}
