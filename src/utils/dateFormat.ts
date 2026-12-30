export function formatDueLabel(iso: string | null): string {
  if (!iso) return 'No due date';
  const hasTime = /T\d{2}:\d{2}/.test(iso);
  const date = hasTime ? new Date(iso) : new Date(`${iso.slice(0, 10)}T12:00:00`);
  if (Number.isNaN(date.getTime())) return 'Scheduled';

  const now = new Date();
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const startOfTarget = new Date(
    date.getFullYear(),
    date.getMonth(),
    date.getDate()
  );
  const diffDays = Math.round(
    (startOfTarget.getTime() - startOfToday.getTime()) / (1000 * 60 * 60 * 24)
  );

  if (!hasTime) {
    if (diffDays < 0) return 'Overdue';
    if (diffDays === 0) return 'Today';
    if (diffDays === 1) return 'Tomorrow';
    return date.toLocaleDateString([], { month: 'short', day: 'numeric' });
  }

  const timeStr = date.toLocaleTimeString([], {
    hour: 'numeric',
    minute: '2-digit',
  });

  if (diffDays < 0) return 'Overdue';
  if (diffDays === 0) return `Today, ${timeStr}`;
  if (diffDays === 1) return `Tomorrow, ${timeStr}`;

  return date.toLocaleDateString([], {
    month: 'short',
    day: 'numeric',
  });
}

export function isDueTodayOrOverdue(iso: string | null): boolean {
  if (!iso) return false;
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return false;
  const now = new Date();
  const endOfToday = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate(),
    23,
    59,
    59
  );
  return date.getTime() <= endOfToday.getTime();
}

export function formatEventTime(iso: string): string {
  if (!/T\d{2}:\d{2}/.test(iso)) return 'All day';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleTimeString([], {
    hour: '2-digit',
    minute: '2-digit',
  });
}

export function getEventTimingStatus(iso: string): 'next' | 'upcoming' | 'later' {
  if (!/T\d{2}:\d{2}/.test(iso)) return 'next';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return 'upcoming';
  const diffMinutes = (date.getTime() - Date.now()) / (1000 * 60);
  if (diffMinutes >= -15 && diffMinutes <= 120) return 'next';
  if (diffMinutes > 120) return 'upcoming';
  return 'later';
}

export function formatRelativeTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '';
  const diffSec = Math.max(0, Math.floor((Date.now() - date.getTime()) / 1000));
  if (diffSec < 60) return 'Just now';
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m ago`;
  const diffHr = Math.floor(diffMin / 60);
  if (diffHr < 24) return `${diffHr}h ago`;
  const diffDays = Math.floor(diffHr / 24);
  return `${diffDays}d ago`;
}

export function addDaysToDateKey(dateKey: string, days: number): string {
  const [y, m, d] = dateKey.slice(0, 10).split('-').map(Number);
  if (!y || !m || !d) return dateKey.slice(0, 10);
  const dt = new Date(Date.UTC(y, m - 1, d + days));
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${dt.getUTCFullYear()}-${pad(dt.getUTCMonth() + 1)}-${pad(
    dt.getUTCDate()
  )}`;
}

export function toLocalDateKey(iso: string): string {
  const trimmed = iso.trim();
  if (/^\d{4}-\d{2}-\d{2}$/.test(trimmed)) return trimmed;
  const d = new Date(trimmed);
  if (Number.isNaN(d.getTime())) return trimmed.slice(0, 10);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function diffDaysInclusive(startKey: string, endKey: string): number {
  const [sy, sm, sd] = startKey.slice(0, 10).split('-').map(Number);
  const [ey, em, ed] = endKey.slice(0, 10).split('-').map(Number);
  if (!sy || !sm || !sd || !ey || !em || !ed) return 1;
  const startMs = Date.UTC(sy, sm - 1, sd);
  const endMs = Date.UTC(ey, em - 1, ed);
  return Math.max(1, Math.round((endMs - startMs) / (1000 * 60 * 60 * 24)) + 1);
}

export function getInclusiveDateRange(ev: {
  startAt: string;
  endAt: string | null;
  allDay?: boolean;
}): { startKey: string; endKey: string; isAllDay: boolean; isMultiDay: boolean; dayCount: number } {
  const startKey = toLocalDateKey(ev.startAt);
  const isAllDay = Boolean(ev.allDay) || !/T\d{2}:\d{2}/.test(ev.startAt);
  if (!ev.endAt) {
    return { startKey, endKey: startKey, isAllDay, isMultiDay: false, dayCount: 1 };
  }
  const rawEndKey = toLocalDateKey(ev.endAt);
  const endIsDateOnly = !/T\d{2}:\d{2}/.test(ev.endAt);
  let endKey =
    isAllDay && endIsDateOnly && rawEndKey > startKey
      ? addDaysToDateKey(rawEndKey, -1)
      : rawEndKey;
  if (endKey < startKey) endKey = startKey;
  const dayCount = diffDaysInclusive(startKey, endKey);
  return {
    startKey,
    endKey,
    isAllDay,
    isMultiDay: endKey > startKey,
    dayCount,
  };
}

export function formatShortDateKey(dateKey: string): string {
  const [y, m, d] = dateKey.slice(0, 10).split('-').map(Number);
  if (!y || !m || !d) return dateKey;
  const dt = new Date(y, m - 1, d);
  return dt.toLocaleDateString('en-US', {
    month: 'short',
    day: 'numeric',
    year: y !== new Date().getFullYear() ? 'numeric' : undefined,
  });
}

export function formatAvailabilityLabel(availability: string): string {
  if (availability === 'free') return 'Free';
  if (availability === 'out_of_office') return 'Out of Office';
  return 'Busy';
}
