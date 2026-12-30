import { useEffect, useRef, useState } from 'react';
import {
  AudioLines,
  Calendar,
  Check,
  Mic,
  NotebookPen,
  Paperclip,
  Plus,
  Sparkles,
  SquareCheck,
  X,
} from 'lucide-react';
import { AnimatePresence, motion } from 'motion/react';
import type { PriorityLevel } from '../../types/models';
import {
  routeUnifiedInput,
  type CaptureMode,
  type QuickCaptureDraft,
  type ResolvedCaptureKind,
} from '../../utils/quickCapture';

interface MessageComposerProps {
  onSaveDraft: (draft: QuickCaptureDraft) => Promise<void>;
  onAskNexus: (prompt: string) => void;
}

const MODE_OPTIONS: {
  id: CaptureMode;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
}[] = [
  { id: 'auto', label: 'Auto Detect', icon: Sparkles },
  { id: 'task', label: 'Task', icon: SquareCheck },
  { id: 'note', label: 'Note', icon: NotebookPen },
  { id: 'event', label: 'Event', icon: Calendar },
];

export function MessageComposer({
  onSaveDraft,
  onAskNexus,
}: MessageComposerProps) {
  const [message, setMessage] = useState('');
  const [mode, setMode] = useState<CaptureMode>('auto');
  const [menuOpen, setMenuOpen] = useState(false);
  const [feedback, setFeedback] = useState<{
    kind: 'clarification' | 'hint';
    text: string;
  } | null>(null);
  const [draft, setDraft] = useState<QuickCaptureDraft | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false);
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [menuOpen]);

  const handleParseSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = message.trim();
    if (!trimmed || submitting) return;

    const routed = routeUnifiedInput(trimmed, mode);
    if (routed.route === 'ai_chat') {
      setMessage('');
      setDraft(null);
      setFeedback(null);
      onAskNexus(routed.prompt);
      return;
    }

    const parsed = routed.result;
    if (parsed.status === 'conversation_hint') {
      setMessage('');
      setDraft(null);
      setFeedback(null);
      onAskNexus(trimmed);
      return;
    }
    if (parsed.status === 'clarification') {
      setDraft(null);
      setFeedback({ kind: 'clarification', text: parsed.message });
      return;
    }

    setFeedback(null);
    setDraft(parsed.draft);
  };

  const handleConfirmSave = async () => {
    if (!draft || submitting) return;
    if (!draft.title.trim()) {
      setFeedback({ kind: 'clarification', text: 'Title cannot be empty.' });
      return;
    }
    if (draft.kind === 'event' && !draft.date) {
      setFeedback({
        kind: 'clarification',
        text: 'Please choose a date for this event.',
      });
      return;
    }
    if (
      draft.kind === 'event' &&
      !draft.allDay &&
      draft.startTime &&
      draft.endTime &&
      draft.endTime < draft.startTime
    ) {
      setFeedback({
        kind: 'clarification',
        text: 'End time cannot be earlier than start time.',
      });
      return;
    }

    setSubmitting(true);
    setFeedback(null);
    try {
      await onSaveDraft(draft);
      setDraft(null);
      setMessage('');
    } catch (err) {
      setFeedback({
        kind: 'clarification',
        text: typeof err === 'string' ? err : (err as Error).message,
      });
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="relative w-full shrink-0">
      {/* Compact Clarification / Conversation Hint Pill */}
      <AnimatePresence>
        {feedback && (
          <motion.div
            initial={{ opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 4 }}
            transition={{ duration: 0.15 }}
            className={`mb-1.5 ml-[68px] inline-flex items-center gap-2 rounded-full border px-3.5 py-1 text-[11.5px] backdrop-blur-md ${
              feedback.kind === 'hint'
                ? 'border-[#A9BCE1]/35 bg-black/85 text-[#A9BCE1]'
                : 'border-[#FFDA66]/35 bg-black/85 text-[#FFDA66]'
            }`}
          >
            <span>{feedback.text}</span>
            {feedback.kind === 'hint' && (
              <button
                type="button"
                onClick={() => {
                  const current = message.trim();
                  setFeedback(null);
                  setMessage('');
                  if (current) onAskNexus(current);
                }}
                className="cursor-pointer rounded-full bg-[#A9BCE1]/20 px-2 py-0.5 font-medium text-white hover:bg-[#A9BCE1]/35"
              >
                Ask NEXUS →
              </button>
            )}
            <button
              type="button"
              onClick={() => setFeedback(null)}
              aria-label="Dismiss message"
              className="cursor-pointer opacity-70 hover:opacity-100"
            >
              <X className="h-3 w-3" />
            </button>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Compact Structured Quick Capture Preview */}
      <AnimatePresence>
        {draft && (
          <motion.div
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 6 }}
            transition={{ duration: 0.16 }}
            className="mx-[16px] mb-2 flex flex-wrap items-center gap-2 rounded-[18px] border border-white/20 bg-[#141B25]/95 px-3.5 py-2.5 shadow-2xl backdrop-blur-md"
          >
            <select
              aria-label="Capture type"
              value={draft.kind}
              onChange={(e) => {
                const nextKind = e.target.value as ResolvedCaptureKind;
                setDraft((prev) =>
                  prev
                    ? {
                        ...prev,
                        kind: nextKind,
                        allDay: nextKind === 'event' && !prev.startTime,
                      }
                    : null
                );
              }}
              className="cursor-pointer rounded-full border border-white/15 bg-[#222834] px-2.5 py-1 text-[11.5px] font-medium capitalize text-[#A9BCE1] focus:outline-none"
            >
              <option value="task">Task</option>
              <option value="event">Event</option>
              <option value="note">Note</option>
            </select>

            <input
              type="text"
              value={draft.title}
              onChange={(e) =>
                setDraft((prev) =>
                  prev ? { ...prev, title: e.target.value } : null
                )
              }
              aria-label="Preview title"
              placeholder="Title…"
              className="min-w-[180px] flex-1 rounded-[10px] border border-white/15 bg-[#222834] px-2.5 py-1 text-[12.5px] text-white focus:border-white/40 focus:outline-none"
            />

            {draft.kind !== 'note' && (
              <>
                <input
                  type="date"
                  value={draft.date ?? ''}
                  onChange={(e) =>
                    setDraft((prev) =>
                      prev ? { ...prev, date: e.target.value || null } : null
                    )
                  }
                  aria-label="Preview date"
                  className="rounded-[10px] border border-white/15 bg-[#222834] px-2 py-1 text-[11.5px] text-white focus:outline-none"
                />

                <input
                  type="time"
                  value={draft.allDay ? '' : draft.startTime ?? ''}
                  onChange={(e) => {
                    const val = e.target.value || null;
                    setDraft((prev) =>
                      prev
                        ? { ...prev, startTime: val, allDay: val === null }
                        : null
                    );
                  }}
                  aria-label="Preview start time"
                  title="Leave blank for no specific time / all-day"
                  className="rounded-[10px] border border-white/15 bg-[#222834] px-2 py-1 text-[11.5px] text-white focus:outline-none"
                />
              </>
            )}

            {draft.kind === 'task' && (
              <select
                aria-label="Preview priority"
                value={draft.priority}
                onChange={(e) =>
                  setDraft((prev) =>
                    prev
                      ? { ...prev, priority: e.target.value as PriorityLevel }
                      : null
                  )
                }
                className="cursor-pointer rounded-full border border-white/15 bg-[#222834] px-2.5 py-1 text-[11.5px] capitalize text-white focus:outline-none"
              >
                <option value="high">High</option>
                <option value="normal">Normal</option>
                <option value="low">Low</option>
              </select>
            )}

            {draft.kind === 'event' && (
              <span className="rounded-full bg-white/[0.07] px-2 py-0.5 text-[11px] text-white/70">
                {draft.allDay || !draft.startTime ? 'All day' : draft.startTime}
              </span>
            )}

            <div className="ml-auto flex items-center gap-1.5">
              <button
                type="button"
                onClick={handleConfirmSave}
                disabled={submitting}
                className="flex cursor-pointer items-center gap-1 rounded-full border border-white/25 bg-white/15 px-3 py-1 text-[11.5px] font-medium text-white transition-colors hover:bg-white/25 disabled:opacity-50"
              >
                <Check className="h-3.5 w-3.5 text-[#A9BCE1]" />
                <span>{submitting ? 'Saving…' : 'Save'}</span>
              </button>
              <button
                type="button"
                onClick={() => setDraft(null)}
                aria-label="Cancel preview"
                className="cursor-pointer rounded-full bg-white/10 p-1 text-white/70 hover:bg-white/20 hover:text-white"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      <form
        onSubmit={handleParseSubmit}
        className="flex h-[60px] w-full items-end gap-[8px] px-[16px] py-[8px]"
      >
        {/* Attach Button */}
        <button
          type="button"
          aria-label="Attach file"
          title="Attach file"
          className="flex h-[44px] w-[44px] shrink-0 cursor-pointer items-center justify-center rounded-[41px] text-black transition-all duration-150 ease-out hover:brightness-105 active:scale-[0.95] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/70"
          style={{
            background: 'var(--bg-composer)',
            border: 'var(--border-composer)',
            boxShadow: 'var(--shadow-composer)',
          }}
        >
          <Paperclip className="h-[17px] w-[17px]" strokeWidth={2} />
        </button>

        {/* Unified Message / Quick Capture Input Pill */}
        <div
          className="flex h-[44px] min-w-0 flex-1 items-center gap-2 rounded-[41px] px-[18px]"
          style={{
            background: 'var(--bg-composer)',
            border: 'var(--border-composer)',
            boxShadow: 'var(--shadow-composer)',
          }}
        >
          {mode !== 'auto' && (
            <button
              type="button"
              onClick={() => setMode('auto')}
              title="Click to return to Auto Detect"
              className="shrink-0 cursor-pointer rounded-full bg-black/15 px-2 py-0.5 text-[11px] font-semibold capitalize text-black/80 hover:bg-black/25"
            >
              {mode} ×
            </button>
          )}
          <input
            type="text"
            value={message}
            onChange={(e) => {
              setMessage(e.target.value);
              if (feedback) setFeedback(null);
            }}
            placeholder="Message NEXUS or tell it what to do..."
            aria-label="Message NEXUS or tell it what to do"
            className="h-full w-full bg-transparent text-[15px] font-normal text-[#111318] placeholder:text-[rgba(0,0,0,0.35)] focus:outline-none"
          />
        </div>

        {/* Optional Mode Override (+) */}
        <div ref={menuRef} className="relative shrink-0">
          <AnimatePresence>
            {menuOpen && (
              <motion.div
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: 6 }}
                transition={{ duration: 0.14 }}
                className="absolute right-0 bottom-[52px] z-50 flex w-[144px] flex-col gap-1 rounded-[16px] border border-white/20 bg-[#141B25]/95 p-1.5 shadow-2xl backdrop-blur-md"
              >
                {MODE_OPTIONS.map((opt) => {
                  const Icon = opt.icon;
                  const active = mode === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() => {
                        setMode(opt.id);
                        setMenuOpen(false);
                        setFeedback(null);
                      }}
                      className={`flex w-full cursor-pointer items-center gap-2 rounded-[10px] px-2.5 py-1.5 text-left text-[12.5px] font-medium transition-colors ${
                        active
                          ? 'bg-white/15 text-white'
                          : 'text-white/75 hover:bg-white/10 hover:text-white'
                      }`}
                    >
                      <Icon className="h-3.5 w-3.5 text-[#A9BCE1]" />
                      <span>{opt.label}</span>
                    </button>
                  );
                })}
              </motion.div>
            )}
          </AnimatePresence>

          <button
            type="button"
            onClick={() => setMenuOpen((prev) => !prev)}
            aria-label="Optional capture mode override"
            title="Optional mode override (Auto / Task / Note / Event)"
            className="flex h-[44px] w-[44px] shrink-0 cursor-pointer items-center justify-center rounded-[41px] text-black transition-all duration-150 ease-out hover:brightness-105 active:scale-[0.95] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/70"
            style={{
              background: 'var(--bg-composer)',
              border: 'var(--border-composer)',
              boxShadow: 'var(--shadow-composer)',
            }}
          >
            <Plus className="h-[18px] w-[18px]" strokeWidth={2.2} />
          </button>
        </div>

        {/* Voice Input */}
        <button
          type="button"
          aria-label="Voice input"
          title="Voice input"
          className="flex h-[44px] w-[44px] shrink-0 cursor-pointer items-center justify-center rounded-[41px] text-black transition-all duration-150 ease-out hover:brightness-105 active:scale-[0.95] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/70"
          style={{
            background: 'var(--bg-composer)',
            border: 'var(--border-composer)',
            boxShadow: 'var(--shadow-composer)',
          }}
        >
          <Mic className="h-[18px] w-[18px]" strokeWidth={2} />
        </button>

        {/* Preview / Capture Submit */}
        <button
          type="submit"
          disabled={submitting}
          aria-label="Parse quick capture"
          title="Parse quick capture"
          className="flex h-[44px] w-[44px] shrink-0 cursor-pointer items-center justify-center rounded-[41px] text-black transition-all duration-150 ease-out hover:brightness-105 active:scale-[0.95] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/70 disabled:opacity-60"
          style={{
            background: 'var(--bg-composer)',
            border: 'var(--border-composer)',
            boxShadow: 'var(--shadow-composer)',
          }}
        >
          <AudioLines className="h-[18px] w-[18px]" strokeWidth={2.2} />
        </button>
      </form>
    </div>
  );
}
