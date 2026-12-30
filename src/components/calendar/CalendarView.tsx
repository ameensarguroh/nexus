import { useMemo, useState } from 'react';
import {
  Calendar as CalendarIcon,
  ChevronLeft,
  ChevronRight,
  Clock,
  Edit3,
  FolderKanban,
  MapPin,
  Plus,
  Trash2,
} from 'lucide-react';
import { useEvents } from '../../hooks/useEvents';
import { useProjects } from '../../hooks/useProjects';
import { getErrorMessage } from '../../services/api';
import type {
  CalendarEvent,
  CreateEventInput,
  UpdateEventInput,
} from '../../types/models';
import {
  addDaysToDateKey,
  formatAvailabilityLabel,
  formatEventTime,
  formatShortDateKey,
  getInclusiveDateRange,
} from '../../utils/dateFormat';
import { EventFormModal } from './EventFormModal';

interface CalendarViewProps {
  onDataChanged: () => Promise<void>;
  onNotify: (msg: string) => void;
}

type CalendarMode = 'month' | 'agenda';

function toDateKey(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(
    date.getDate()
  )}`;
}

function getAvailabilityBadgeClass(availability: string): string {
  if (availability === 'free') {
    return 'bg-emerald-400/15 text-emerald-300';
  }
  if (availability === 'out_of_office') {
    return 'bg-amber-400/15 text-amber-300';
  }
  return 'bg-white/[0.08] text-white/65';
}

function getDurationDotClass(availability: string): string {
  if (availability === 'free') return 'bg-emerald-400';
  if (availability === 'out_of_office') return 'bg-amber-400';
  return 'bg-[#A9BCE1]';
}

export function CalendarView({ onDataChanged, onNotify }: CalendarViewProps) {
  const { events, loading, error, createEvent, updateEvent, deleteEvent } =
    useEvents();
  const { projects } = useProjects();

  const todayKey = useMemo(() => toDateKey(new Date()), []);
  const [mode, setMode] = useState<CalendarMode>('month');
  const [cursorMonth, setCursorMonth] = useState<Date>(() => {
    const now = new Date();
    return new Date(now.getFullYear(), now.getMonth(), 1);
  });
  const [selectedDateKey, setSelectedDateKey] = useState<string>(todayKey);
  const [modalEvent, setModalEvent] = useState<CalendarEvent | null | 'new'>(
    null
  );
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const projectMap = useMemo(() => {
    const map = new Map<string, string>();
    for (const p of projects) map.set(p.id, p.name);
    return map;
  }, [projects]);

  const eventsByDate = useMemo(() => {
    const map = new Map<string, CalendarEvent[]>();
    for (const ev of events) {
      const { startKey, endKey } = getInclusiveDateRange(ev);
      let cursor = startKey;
      // Guard against runaway spans (cap display expansion at 366 days)
      let guard = 0;
      while (cursor <= endKey && guard < 366) {
        const list = map.get(cursor) ?? [];
        list.push(ev);
        map.set(cursor, list);
        cursor = addDaysToDateKey(cursor, 1);
        guard += 1;
      }
    }
    return map;
  }, [events]);

  const monthDays = useMemo(() => {
    const year = cursorMonth.getFullYear();
    const month = cursorMonth.getMonth();
    const firstWeekday = new Date(year, month, 1).getDay();
    const daysInMonth = new Date(year, month + 1, 0).getDate();
    const cells: { key: string; day: number; inMonth: boolean }[] = [];

    const prevDays = new Date(year, month, 0).getDate();
    for (let i = firstWeekday - 1; i >= 0; i--) {
      const d = new Date(year, month - 1, prevDays - i);
      cells.push({ key: toDateKey(d), day: d.getDate(), inMonth: false });
    }
    for (let day = 1; day <= daysInMonth; day++) {
      const d = new Date(year, month, day);
      cells.push({ key: toDateKey(d), day, inMonth: true });
    }
    const remaining = 42 - cells.length;
    for (let i = 1; i <= remaining; i++) {
      const d = new Date(year, month + 1, i);
      cells.push({ key: toDateKey(d), day: d.getDate(), inMonth: false });
    }
    return cells;
  }, [cursorMonth]);

  const selectedDayEvents = useMemo(
    () => eventsByDate.get(selectedDateKey) ?? [],
    [eventsByDate, selectedDateKey]
  );

  const agendaGroups = useMemo(() => {
    const today: CalendarEvent[] = [];
    const upcoming: CalendarEvent[] = [];
    const past: CalendarEvent[] = [];
    for (const ev of events) {
      const { startKey, endKey } = getInclusiveDateRange(ev);
      if (startKey <= todayKey && endKey >= todayKey) today.push(ev);
      else if (startKey > todayKey) upcoming.push(ev);
      else past.push(ev);
    }
    return { today, upcoming, past: past.reverse() };
  }, [events, todayKey]);

  const handleSaveEvent = async (
    payload: CreateEventInput | UpdateEventInput
  ) => {
    if ('id' in payload) {
      await updateEvent(payload);
      onNotify(`Updated "${payload.title ?? 'event'}"`);
    } else {
      const created = await createEvent(payload);
      onNotify(`Scheduled "${created.title}"`);
    }
    await onDataChanged();
  };

  const handleDeleteEvent = async (ev: CalendarEvent) => {
    try {
      await deleteEvent(ev.id);
      setConfirmDeleteId(null);
      await onDataChanged();
      onNotify(`Deleted "${ev.title}"`);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const monthLabel = cursorMonth.toLocaleDateString('en-US', {
    month: 'long',
    year: 'numeric',
  });

  const renderEventRow = (ev: CalendarEvent, muted = false) => {
    const projectName = ev.projectId ? projectMap.get(ev.projectId) : null;
    const range = getInclusiveDateRange(ev);
    const isToday = range.startKey <= todayKey && range.endKey >= todayKey;
    const isDuration = ev.eventKind === 'duration' || range.isMultiDay;

    const timingLabel = isDuration
      ? range.isMultiDay
        ? `${formatShortDateKey(range.startKey)} – ${formatShortDateKey(
            range.endKey
          )} · ${range.dayCount} days`
        : `${formatShortDateKey(range.startKey)} · All day`
      : `${formatEventTime(ev.startAt)}${
          ev.endAt && !range.isAllDay ? ` – ${formatEventTime(ev.endAt)}` : ''
        }`;

    return (
      <div
        key={ev.id}
        className={`flex items-center justify-between gap-3 rounded-[14px] border px-3.5 py-2.5 transition-all duration-150 ${
          muted
            ? 'border-white/10 bg-[#222834]/60 opacity-70 hover:opacity-100'
            : isToday
            ? 'border-[#A9BCE1]/35 bg-[#222834] hover:border-[#A9BCE1]/60 hover:bg-[#272f3d]'
            : 'border-white/15 bg-[#222834] hover:border-white/30 hover:bg-[#272f3d]'
        }`}
      >
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="truncate text-[13.5px] font-medium text-white">
              {ev.title}
            </span>
            <span className="rounded-full bg-white/[0.08] px-2 py-0.5 text-[10.5px] capitalize text-[#A9BCE1]">
              {ev.eventType}
            </span>
            {(isDuration || ev.availability !== 'busy') && (
              <span
                className={`rounded-full px-2 py-0.5 text-[10.5px] ${getAvailabilityBadgeClass(
                  ev.availability
                )}`}
              >
                {formatAvailabilityLabel(ev.availability)}
              </span>
            )}
            {projectName && (
              <span className="flex items-center gap-1 rounded-full bg-white/[0.06] px-2 py-0.5 text-[10.5px] text-white/75">
                <FolderKanban className="h-3 w-3" />
                {projectName}
              </span>
            )}
          </div>

          <div className="mt-1 flex flex-wrap items-center gap-3 text-[11.5px] text-white/55">
            <span className="flex items-center gap-1 tabular-nums">
              <Clock className="h-3 w-3" />
              {timingLabel}
            </span>
            {ev.location && (
              <span className="flex items-center gap-1">
                <MapPin className="h-3 w-3" />
                {ev.location}
              </span>
            )}
            {ev.description && (
              <span className="truncate">{ev.description}</span>
            )}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={() => setModalEvent(ev)}
            aria-label="Edit event"
            className="cursor-pointer rounded-full p-1.5 text-white/55 transition-colors hover:bg-white/10 hover:text-white"
          >
            <Edit3 className="h-3.5 w-3.5" />
          </button>

          {confirmDeleteId === ev.id ? (
            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={() => handleDeleteEvent(ev)}
                className="cursor-pointer rounded-full bg-red-500/80 px-2 py-0.5 text-[10.5px] font-medium text-white hover:bg-red-500"
              >
                Confirm
              </button>
              <button
                type="button"
                onClick={() => setConfirmDeleteId(null)}
                className="cursor-pointer rounded-full bg-white/10 px-2 py-0.5 text-[10.5px] text-white/80 hover:bg-white/20"
              >
                Cancel
              </button>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setConfirmDeleteId(ev.id)}
              aria-label="Delete event"
              className="cursor-pointer rounded-full p-1.5 text-red-300/70 transition-colors hover:bg-red-500/20 hover:text-red-200"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </button>
          )}
        </div>
      </div>
    );
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-[10px]">
      {/* Top Toolbar */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-3 rounded-[25px] px-[18px] py-[10px]"
        style={{
          background: 'var(--bg-card)',
          border: 'var(--border-card)',
          backdropFilter: 'blur(var(--blur-card))',
          WebkitBackdropFilter: 'blur(var(--blur-card))',
        }}
      >
        <div className="flex items-center gap-2">
          {(['month', 'agenda'] as const).map((m) => {
            const active = mode === m;
            return (
              <button
                key={m}
                type="button"
                onClick={() => setMode(m)}
                className={`cursor-pointer rounded-full px-3.5 py-1 text-[12px] font-medium capitalize transition-all duration-150 active:scale-[0.97] ${
                  active
                    ? 'text-white'
                    : 'text-white/60 hover:bg-white/[0.08] hover:text-white'
                }`}
                style={
                  active
                    ? {
                        background: 'var(--bg-pill-glass)',
                        boxShadow: 'var(--shadow-pill-glass)',
                      }
                    : undefined
                }
              >
                {m} View
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-2">
          {mode === 'month' && (
            <div className="flex items-center gap-1 rounded-full border border-white/15 bg-[#222834] px-2 py-0.5">
              <button
                type="button"
                onClick={() =>
                  setCursorMonth(
                    (d) => new Date(d.getFullYear(), d.getMonth() - 1, 1)
                  )
                }
                aria-label="Previous month"
                className="cursor-pointer rounded-full p-1 text-white/70 hover:bg-white/10 hover:text-white"
              >
                <ChevronLeft className="h-3.5 w-3.5" />
              </button>
              <span className="min-w-[120px] text-center text-[12px] font-medium text-white">
                {monthLabel}
              </span>
              <button
                type="button"
                onClick={() =>
                  setCursorMonth(
                    (d) => new Date(d.getFullYear(), d.getMonth() + 1, 1)
                  )
                }
                aria-label="Next month"
                className="cursor-pointer rounded-full p-1 text-white/70 hover:bg-white/10 hover:text-white"
              >
                <ChevronRight className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => {
                  const now = new Date();
                  setCursorMonth(new Date(now.getFullYear(), now.getMonth(), 1));
                  setSelectedDateKey(todayKey);
                }}
                className="ml-1 cursor-pointer rounded-full bg-white/10 px-2 py-0.5 text-[11px] text-white/85 hover:bg-white/20"
              >
                Today
              </button>
            </div>
          )}

          <button
            type="button"
            onClick={() => setModalEvent('new')}
            className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/25 bg-white/15 px-3.5 py-1 text-[12px] font-medium text-white transition-all duration-150 hover:bg-white/25 active:scale-[0.97]"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>New Event</span>
          </button>
        </div>
      </div>

      {/* Main Calendar Body */}
      {loading ? (
        <div
          className="flex flex-1 items-center justify-center rounded-[25px] text-[13px] text-white/50"
          style={{
            background: 'var(--bg-card)',
            border: 'var(--border-card)',
          }}
        >
          Loading calendar events…
        </div>
      ) : error ? (
        <div
          className="flex flex-1 items-center justify-center rounded-[25px] text-[13px] text-red-300"
          style={{
            background: 'var(--bg-card)',
            border: 'var(--border-card)',
          }}
        >
          {error}
        </div>
      ) : mode === 'month' ? (
        <div className="grid min-h-0 flex-1 grid-cols-12 gap-[10px]">
          {/* Month Grid */}
          <section
            className="col-span-7 flex min-h-0 flex-col overflow-hidden rounded-[25px] p-3"
            style={{
              background: 'var(--bg-card)',
              border: 'var(--border-card)',
              backdropFilter: 'blur(var(--blur-card))',
              WebkitBackdropFilter: 'blur(var(--blur-card))',
            }}
          >
            <div className="mb-2 grid grid-cols-7 gap-1 text-center text-[11px] font-semibold text-white/50">
              {['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'].map((d) => (
                <div key={d} className="py-1">
                  {d}
                </div>
              ))}
            </div>

            <div className="grid min-h-0 flex-1 grid-cols-7 grid-rows-6 gap-1.5">
              {monthDays.map((cell) => {
                const dayEvents = eventsByDate.get(cell.key) ?? [];
                const isToday = cell.key === todayKey;
                const isSelected = cell.key === selectedDateKey;

                return (
                  <button
                    key={cell.key}
                    type="button"
                    onClick={() => setSelectedDateKey(cell.key)}
                    className={`flex cursor-pointer flex-col items-start justify-between rounded-[12px] border p-1.5 text-left transition-all duration-150 ${
                      isSelected
                        ? 'border-[#A9BCE1] bg-[#2a3242]'
                        : isToday
                        ? 'border-[#FFDA66]/50 bg-[#222834]'
                        : 'border-white/10 bg-[#222834]/60 hover:border-white/25 hover:bg-[#272f3d]'
                    } ${cell.inMonth ? '' : 'opacity-40'}`}
                  >
                    <span
                      className={`text-[11.5px] font-medium ${
                        isToday ? 'text-[#FFDA66]' : 'text-white/90'
                      }`}
                    >
                      {cell.day}
                    </span>
                    {dayEvents.length > 0 && (
                      <div className="flex w-full flex-col gap-0.5 overflow-hidden">
                        {dayEvents.slice(0, 2).map((ev) => {
                          const r = getInclusiveDateRange(ev);
                          const isSpan = ev.eventKind === 'duration' || r.isMultiDay;
                          return (
                            <div
                              key={ev.id}
                              className={`flex w-full items-center gap-1 overflow-hidden ${
                                isSpan
                                  ? 'rounded px-1 py-0.5 bg-white/[0.07]'
                                  : ''
                              }`}
                            >
                              <span
                                className={`h-1.5 w-1.5 shrink-0 rounded-full ${getDurationDotClass(
                                  ev.availability
                                )}`}
                              />
                              <span className="truncate text-[9.5px] text-white/75">
                                {ev.title}
                              </span>
                            </div>
                          );
                        })}
                        {dayEvents.length > 2 && (
                          <span className="text-[9px] text-white/45">
                            +{dayEvents.length - 2} more
                          </span>
                        )}
                      </div>
                    )}
                  </button>
                );
              })}
            </div>
          </section>

          {/* Selected Day Agenda */}
          <section
            className="col-span-5 flex min-h-0 flex-col overflow-hidden rounded-[25px]"
            style={{
              background: 'var(--bg-card)',
              border: 'var(--border-card)',
              backdropFilter: 'blur(var(--blur-card))',
              WebkitBackdropFilter: 'blur(var(--blur-card))',
            }}
          >
            <div
              className="flex h-[38px] shrink-0 items-center justify-between px-[15px]"
              style={{ background: 'var(--bg-card-header)' }}
            >
              <span className="text-[14px] font-medium text-white">
                {selectedDateKey === todayKey
                  ? `Today (${selectedDateKey})`
                  : selectedDateKey}
              </span>
              <span className="text-[12px] text-white/55 tabular-nums">
                {selectedDayEvents.length}
              </span>
            </div>

            <div className="nexus-scroll flex flex-1 flex-col gap-2 overflow-y-auto p-[12px]">
              {selectedDayEvents.length === 0 ? (
                <div className="flex flex-1 flex-col items-center justify-center gap-2 text-center text-[13px] text-white/50">
                  <CalendarIcon className="h-7 w-7 text-white/30" />
                  <span>No events on this date.</span>
                </div>
              ) : (
                selectedDayEvents.map((ev) => renderEventRow(ev))
              )}
            </div>
          </section>
        </div>
      ) : (
        /* Agenda View */
        <section
          className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-[25px]"
          style={{
            background: 'var(--bg-card)',
            border: 'var(--border-card)',
            backdropFilter: 'blur(var(--blur-card))',
            WebkitBackdropFilter: 'blur(var(--blur-card))',
          }}
        >
          <div
            className="flex h-[38px] shrink-0 items-center justify-between px-[16px]"
            style={{ background: 'var(--bg-card-header)' }}
          >
            <span className="text-[14px] font-medium text-white">Agenda</span>
            <span className="text-[12px] text-white/55 tabular-nums">
              {events.length}
            </span>
          </div>

          <div className="nexus-scroll flex flex-1 flex-col gap-4 overflow-y-auto p-[14px]">
            {events.length === 0 ? (
              <div className="flex flex-1 flex-col items-center justify-center gap-2 text-center text-[13px] text-white/50">
                <CalendarIcon className="h-7 w-7 text-white/30" />
                <span>No events scheduled yet.</span>
              </div>
            ) : (
              <>
                {agendaGroups.today.length > 0 && (
                  <div className="flex flex-col gap-2">
                    <h3 className="text-[12px] font-semibold uppercase tracking-wider text-[#FFDA66]">
                      Today
                    </h3>
                    {agendaGroups.today.map((ev) => renderEventRow(ev))}
                  </div>
                )}

                {agendaGroups.upcoming.length > 0 && (
                  <div className="flex flex-col gap-2">
                    <h3 className="text-[12px] font-semibold uppercase tracking-wider text-[#A9BCE1]">
                      Upcoming
                    </h3>
                    {agendaGroups.upcoming.map((ev) => renderEventRow(ev))}
                  </div>
                )}

                {agendaGroups.past.length > 0 && (
                  <div className="flex flex-col gap-2">
                    <h3 className="text-[12px] font-semibold uppercase tracking-wider text-white/45">
                      Past
                    </h3>
                    {agendaGroups.past.map((ev) => renderEventRow(ev, true))}
                  </div>
                )}
              </>
            )}
          </div>
        </section>
      )}

      {modalEvent !== null && (
        <EventFormModal
          initialEvent={modalEvent === 'new' ? null : modalEvent}
          defaultDate={selectedDateKey}
          projects={projects}
          onClose={() => setModalEvent(null)}
          onSave={handleSaveEvent}
        />
      )}
    </div>
  );
}
