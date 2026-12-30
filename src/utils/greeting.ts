export type GreetingPeriod = 'morning' | 'afternoon' | 'evening' | 'night';

/**
 * Returns the greeting period based on local wall-clock hour:
 * - 04:00–11:59: morning
 * - 12:00–16:59: afternoon
 * - 17:00–20:59: evening
 * - 21:00–03:59: night
 */
export function getGreetingPeriod(date: Date = new Date()): GreetingPeriod {
  const hour = date.getHours();
  if (hour >= 4 && hour < 12) return 'morning';
  if (hour >= 12 && hour < 17) return 'afternoon';
  if (hour >= 17 && hour < 21) return 'evening';
  return 'night';
}

export function getTimeBasedGreeting(date: Date = new Date()): string {
  switch (getGreetingPeriod(date)) {
    case 'morning':
      return 'Good Morning';
    case 'afternoon':
      return 'Good Afternoon';
    case 'evening':
      return 'Good Evening';
    case 'night':
      return 'Good Night';
  }
}

export function getLocalDateKey(date: Date = new Date()): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, '0');
  const day = String(date.getDate()).padStart(2, '0');
  return `${year}-${month}-${day}`;
}

export function getTomorrowDateKey(date: Date = new Date()): string {
  const tomorrow = new Date(date.getFullYear(), date.getMonth(), date.getDate() + 1);
  return getLocalDateKey(tomorrow);
}
