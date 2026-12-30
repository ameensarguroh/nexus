import { useState } from 'react';
import { X } from 'lucide-react';
import type {
  CalendarEvent,
  CreateEventInput,
  EventAvailability,
  EventKind,
  EventType,
  Project,
  UpdateEventInput,
} from '../../types/models';
import { addDaysToDateKey, getInclusiveDateRange } from '../../utils/dateFormat';

const EVENT_TYPES: EventType[] = [
  'meeting',
  'lecture',
  'focus',
  'reminder',
  'vacation',
  'leave',
  'travel',
  'exam',
  'availability',
];

const AVAILABILITY_OPTIONS: { value: EventAvailability; label: string }[] = [
  { value: 'busy', label: 'Busy' },
  { value: 'free', label: 'Free' },
  { value: 'out_of_office', label: 'Out of Office' },
];

function splitIsoDateTime(iso: string | null): {
  date: string;
  time: string;
  allDay: boolean;
} {
  if (!iso) return { date: '', time: '', allDay: false };
  if (!/T\d{2}:\d{2}/.test(iso)) {
    return { date: iso.slice(0, 10), time: '', allDay: true };
  }
  const dateObj = new Date(iso);
  if (Number.isNaN(dateObj.getTime())) {
    return { date: iso.slice(0, 10), time: iso.slice(11, 16), allDay: false };
  }
  const pad = (n: number) => String(n).padStart(2, '0');
  return {
    date: `${dateObj.getFullYear()}-${pad(dateObj.getMonth() + 1)}-${pad(
      dateObj.getDate()
    )}`,
    time: `${pad(dateObj.getHours())}:${pad(dateObj.getMinutes())}`,
    allDay: false,
  };
}

interface EventFormModalProps {
  initialEvent?: CalendarEvent | null;
  defaultDate?: string;
  projects: Project[];
  onClose: () => void;
  onSave: (payload: CreateEventInput | UpdateEventInput) => Promise<void>;
}

export function EventFormModal({
  initialEvent,
  defaultDate,
  projects,
  onClose,
  onSave,
}: EventFormModalProps) {
  const isEdit = Boolean(initialEvent);
  const startParts = splitIsoDateTime(initialEvent?.startAt ?? null);
  const endParts = splitIsoDateTime(initialEvent?.endAt ?? null);
  const initialRange = initialEvent
    ? getInclusiveDateRange(initialEvent)
    : null;

  const todayStr = new Date().toISOString().slice(0, 10);
  const defaultStartDate = startParts.date || defaultDate || todayStr;

  const [eventKind, setEventKind] = useState<EventKind>(
    initialEvent?.eventKind === 'duration' || initialRange?.isMultiDay
      ? 'duration'
      : 'single'
  );
  const [title, setTitle] = useState(initialEvent?.title ?? '');
  const [description, setDescription] = useState(
    initialEvent?.description ?? ''
  );
  const [date, setDate] = useState(defaultStartDate);
  const [endDate, setEndDate] = useState(
    initialRange?.endKey || defaultStartDate
  );
  const [allDay, setAllDay] = useState(
    initialEvent ? Boolean(initialEvent.allDay || startParts.allDay) : false
  );
  const [startTime, setStartTime] = useState(startParts.time || '09:00');
  const [endTime, setEndTime] = useState(endParts.time || '');
  const [location, setLocation] = useState(initialEvent?.location ?? '');
  const [eventType, setEventType] = useState<EventType>(
    initialEvent?.eventType ?? 'meeting'
  );
  const [availability, setAvailability] = useState<EventAvailability>(
    initialEvent?.availability ?? 'busy'
  );
  const [projectId, setProjectId] = useState(initialEvent?.projectId ?? '');
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const isDuration = eventKind === 'duration';

  const handleKindChange = (nextKind: EventKind) => {
    setEventKind(nextKind);
    setError(null);
    if (nextKind === 'duration') {
      if (!endDate || endDate < date) setEndDate(date);
      if (!isEdit) {
        setAllDay(true);
        if (eventType === 'meeting') setEventType('vacation');
      }
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = title.trim();
    if (!trimmed) {
      setError('Event title is required.');
      return;
    }
    if (!date || (!allDay && !startTime)) {
      setError('Date and start time are required.');
      return;
    }
    if (isDuration) {
      if (!endDate) {
        setError('End date is required for a duration event.');
        return;
      }
      if (endDate < date) {
        setError('End date cannot be earlier than start date.');
        return;
      }
      if (!allDay && endDate === date && endTime && endTime < startTime) {
        setError('End time cannot be earlier than start time.');
        return;
      }
    } else if (!allDay && endTime && endTime < startTime) {
      setError('End time cannot be earlier than start time.');
      return;
    }

    let startAt: string;
    let endAt: string | null;
    if (allDay) {
      startAt = date;
      // Store exclusive end date for SQLite & Google Calendar API compatibility
      const inclusiveEnd = isDuration ? endDate : date;
      endAt = addDaysToDateKey(inclusiveEnd, 1);
    } else {
      startAt = `${date}T${startTime}:00`;
      if (isDuration) {
        endAt = `${endDate}T${endTime || startTime}:00`;
      } else {
        endAt = endTime ? `${date}T${endTime}:00` : null;
      }
    }

    setSubmitting(true);
    setError(null);
    try {
      const common = {
        title: trimmed,
        description: description.trim(),
        startAt,
        endAt,
        location: location.trim(),
        eventType,
        eventKind,
        availability,
        allDay,
        projectId: projectId || null,
      };
      if (isEdit && initialEvent) {
        await onSave({ id: initialEvent.id, ...common });
      } else {
        await onSave(common);
      }
      onClose();
    } catch (err) {
      setError(typeof err === 'string' ? err : (err as Error).message);
    } finally {
      setSubmitting(false);
    }
  };

  const activeProjects = projects.filter((p) => !p.archived);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm"
      role="dialog"
      aria-modal="true"
      aria-label={isEdit ? 'Edit Event' : 'New Event'}
    >
      <form
        onSubmit={handleSubmit}
        className="w-full max-w-[500px] rounded-[25px] border border-white/20 bg-[#141B25]/95 p-5 shadow-2xl"
      >
        <div className="mb-4 flex items-center justify-between">
          <h3 className="text-[16px] font-semibold text-white">
            {isEdit ? 'Edit Event' : 'Schedule Event'}
          </h3>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close modal"
            className="cursor-pointer rounded-full p-1 text-white/60 transition-colors hover:bg-white/10 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Single vs Duration Toggle */}
        <div className="mb-3 grid grid-cols-2 gap-1.5 rounded-full border border-white/15 bg-[#222834] p-1">
          {([
            { id: 'single', label: 'Single Event' },
            { id: 'duration', label: 'Duration Event' },
          ] as const).map((opt) => {
            const active = eventKind === opt.id;
            return (
              <button
                key={opt.id}
                type="button"
                onClick={() => handleKindChange(opt.id)}
                className={`cursor-pointer rounded-full px-3 py-1.5 text-[12px] font-medium transition-all ${
                  active
                    ? 'bg-white/15 text-white shadow-sm'
                    : 'text-white/55 hover:text-white/85'
                }`}
              >
                {opt.label}
              </button>
            );
          })}
        </div>

        {error && (
          <div className="mb-3 rounded-[10px] border border-red-400/30 bg-red-500/15 px-3 py-2 text-[12px] text-red-200">
            {error}
          </div>
        )}

        <div className="flex flex-col gap-3">
          <label className="flex flex-col gap-1 text-[12px] text-white/70">
            <span>Event Title *</span>
            <input
              type="text"
              autoFocus
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder={
                isDuration
                  ? 'e.g., Winter Vacation / Final Exams'
                  : 'e.g., Product & Design Sync'
              }
              className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:border-white/40 focus:outline-none"
            />
          </label>

          {isDuration ? (
            <div className="grid grid-cols-2 gap-2.5">
              <label className="flex flex-col gap-1 text-[12px] text-white/70">
                <span>Start Date *</span>
                <input
                  type="date"
                  value={date}
                  onChange={(e) => {
                    const next = e.target.value;
                    setDate(next);
                    if (endDate < next) setEndDate(next);
                  }}
                  className="rounded-[10px] border border-white/15 bg-[#222834] px-2.5 py-2 text-[12.5px] text-white focus:border-white/40 focus:outline-none"
                />
              </label>
              <label className="flex flex-col gap-1 text-[12px] text-white/70">
                <span>End Date (inclusive) *</span>
                <input
                  type="date"
                  min={date}
                  value={endDate}
                  onChange={(e) => setEndDate(e.target.value)}
                  className="rounded-[10px] border border-white/15 bg-[#222834] px-2.5 py-2 text-[12.5px] text-white focus:border-white/40 focus:outline-none"
                />
              </label>
            </div>
          ) : (
            <div className="grid grid-cols-3 gap-2.5">
              <label className="flex flex-col gap-1 text-[12px] text-white/70">
                <span>Date *</span>
                <input
                  type="date"
                  value={date}
                  onChange={(e) => setDate(e.target.value)}
                  className="rounded-[10px] border border-white/15 bg-[#222834] px-2.5 py-2 text-[12.5px] text-white focus:border-white/40 focus:outline-none"
                />
              </label>

              <label className="flex flex-col gap-1 text-[12px] text-white/70">
                <span>Start Time</span>
                <input
                  type="time"
                  disabled={allDay}
                  value={allDay ? '' : startTime}
                  onChange={(e) => setStartTime(e.target.value)}
                  className="rounded-[10px] border border-white/15 bg-[#222834] px-2.5 py-2 text-[12.5px] text-white focus:border-white/40 focus:outline-none disabled:opacity-40"
                />
              </label>

              <label className="flex flex-col gap-1 text-[12px] text-white/70">
                <span>End Time</span>
                <input
                  type="time"
                  disabled={allDay}
                  value={allDay ? '' : endTime}
                  onChange={(e) => setEndTime(e.target.value)}
                  className="rounded-[10px] border border-white/15 bg-[#222834] px-2.5 py-2 text-[12.5px] text-white focus:border-white/40 focus:outline-none disabled:opacity-40"
                />
              </label>
            </div>
          )}

          {isDuration && !allDay && (
            <div className="grid grid-cols-2 gap-2.5">
              <label className="flex flex-col gap-1 text-[12px] text-white/70">
                <span>Start Time *</span>
                <input
                  type="time"
                  value={startTime}
                  onChange={(e) => setStartTime(e.target.value)}
                  className="rounded-[10px] border border-white/15 bg-[#222834] px-2.5 py-2 text-[12.5px] text-white focus:border-white/40 focus:outline-none"
                />
              </label>
              <label className="flex flex-col gap-1 text-[12px] text-white/70">
                <span>End Time</span>
                <input
                  type="time"
                  value={endTime}
                  onChange={(e) => setEndTime(e.target.value)}
                  className="rounded-[10px] border border-white/15 bg-[#222834] px-2.5 py-2 text-[12.5px] text-white focus:border-white/40 focus:outline-none"
                />
              </label>
            </div>
          )}

          <label className="flex cursor-pointer items-center gap-2 text-[12px] text-white/75">
            <input
              type="checkbox"
              checked={allDay}
              onChange={(e) => setAllDay(e.target.checked)}
              className="rounded border-white/25 bg-[#222834]"
            />
            <span>All-day event</span>
          </label>

          <div className="grid grid-cols-2 gap-3">
            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Event Type</span>
              <select
                value={eventType}
                onChange={(e) => setEventType(e.target.value as EventType)}
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] capitalize text-white focus:border-white/40 focus:outline-none"
              >
                {EVENT_TYPES.map((t) => (
                  <option key={t} value={t} className="bg-[#141B25] capitalize">
                    {t}
                  </option>
                ))}
              </select>
            </label>

            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Availability</span>
              <select
                value={availability}
                onChange={(e) =>
                  setAvailability(e.target.value as EventAvailability)
                }
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/40 focus:outline-none"
              >
                {AVAILABILITY_OPTIONS.map((opt) => (
                  <option
                    key={opt.value}
                    value={opt.value}
                    className="bg-[#141B25]"
                  >
                    {opt.label}
                  </option>
                ))}
              </select>
            </label>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Location</span>
              <input
                type="text"
                value={location}
                onChange={(e) => setLocation(e.target.value)}
                placeholder="e.g., Dubai / Google Meet"
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:border-white/40 focus:outline-none"
              />
            </label>

            <label className="flex flex-col gap-1 text-[12px] text-white/70">
              <span>Linked Project</span>
              <select
                value={projectId}
                onChange={(e) => setProjectId(e.target.value)}
                className="rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/40 focus:outline-none"
              >
                <option value="" className="bg-[#141B25]">
                  None
                </option>
                {activeProjects.map((p) => (
                  <option key={p.id} value={p.id} className="bg-[#141B25]">
                    {p.name}
                  </option>
                ))}
              </select>
            </label>
          </div>

          <label className="flex flex-col gap-1 text-[12px] text-white/70">
            <span>Description</span>
            <textarea
              rows={2}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Optional agenda or notes…"
              className="resize-none rounded-[10px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white placeholder:text-white/35 focus:border-white/40 focus:outline-none"
            />
          </label>
        </div>

        <div className="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="cursor-pointer rounded-full border border-white/15 bg-white/5 px-4 py-1.5 text-[12.5px] font-medium text-white/80 transition-colors hover:bg-white/10"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={submitting}
            className="cursor-pointer rounded-full border border-white/25 bg-white/15 px-4 py-1.5 text-[12.5px] font-medium text-white transition-all hover:bg-white/25 disabled:opacity-50"
          >
            {submitting ? 'Saving…' : isEdit ? 'Save Changes' : 'Create Event'}
          </button>
        </div>
      </form>
    </div>
  );
}
