import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Calendar,
  FileText,
  NotebookPen,
  Search,
  SquareCheck,
  X,
} from 'lucide-react';
import { AnimatePresence, motion } from 'motion/react';
import { nexusApi } from '../../services/api';
import type { NavSectionId } from '../../types/dashboard';
import { MiniCalendarPopover, WorldClockPopover } from './TopBarPopovers';

export interface SearchResultItem {
  id: string;
  kind: 'task' | 'project' | 'note' | 'event';
  title: string;
  subtitle: string;
  targetSection: NavSectionId;
}

interface UtilityStripProps {
  onNavigateSection: (section: NavSectionId) => void;
}

function formatUtilityDateTime(date: Date): {
  datePart: string;
  timePart: string;
} {
  const datePart = date
    .toLocaleDateString('en-US', {
      weekday: 'short',
      month: 'short',
      day: 'numeric',
    })
    .replace(',', '');

  const timePart = date.toLocaleTimeString('en-US', {
    hour: 'numeric',
    minute: '2-digit',
    hour12: true,
  });

  return { datePart, timePart };
}

const KIND_ICONS = {
  task: SquareCheck,
  project: FileText,
  note: NotebookPen,
  event: Calendar,
};

export function UtilityStrip({ onNavigateSection }: UtilityStripProps) {
  const [now, setNow] = useState<Date>(() => new Date());
  const [searchOpen, setSearchOpen] = useState(false);
  const [dateOpen, setDateOpen] = useState(false);
  const [timeOpen, setTimeOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [items, setItems] = useState<SearchResultItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const timer = window.setInterval(() => {
      setNow(new Date());
    }, 15_000);
    return () => window.clearInterval(timer);
  }, []);

  const loadSearchIndex = useCallback(async () => {
    setLoading(true);
    try {
      const [tasks, projects, notes, events] = await Promise.all([
        nexusApi.listTasks(),
        nexusApi.listProjects(),
        nexusApi.listNotes(),
        nexusApi.listEvents(),
      ]);

      const combined: SearchResultItem[] = [
        ...tasks.map((t) => ({
          id: t.id,
          kind: 'task' as const,
          title: t.title,
          subtitle: `Task • ${t.status}${t.projectName ? ` • ${t.projectName}` : ''}`,
          targetSection: 'tasks' as const,
        })),
        ...projects.map((p) => ({
          id: p.id,
          kind: 'project' as const,
          title: p.name,
          subtitle: `Project • ${p.phase} (${p.progress}%)`,
          targetSection: 'projects' as const,
        })),
        ...notes.map((n) => ({
          id: n.id,
          kind: 'note' as const,
          title: n.title,
          subtitle: `Note • ${n.folder}`,
          targetSection: 'notes' as const,
        })),
        ...events.map((e) => ({
          id: e.id,
          kind: 'event' as const,
          title: e.title,
          subtitle: `Event • ${e.location || e.eventType}`,
          targetSection: 'calendar' as const,
        })),
      ];
      setItems(combined);
    } catch {
      setItems([]);
    } finally {
      setLoading(false);
    }
  }, []);

  const closeSearch = useCallback(() => {
    setSearchOpen(false);
    setQuery('');
    setSelectedIndex(0);
  }, []);

  const openSearch = useCallback(() => {
    setSearchOpen(true);
    setSelectedIndex(0);
    void loadSearchIndex();
  }, [loadSearchIndex]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        if (searchOpen) {
          closeSearch();
        } else {
          openSearch();
        }
      } else if (e.key === 'Escape' && searchOpen) {
        e.preventDefault();
        closeSearch();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [searchOpen, openSearch, closeSearch]);

  useEffect(() => {
    if (!searchOpen && !dateOpen && !timeOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (
        containerRef.current &&
        !containerRef.current.contains(e.target as Node)
      ) {
        if (searchOpen) closeSearch();
        setDateOpen(false);
        setTimeOpen(false);
      }
    };
    window.addEventListener('mousedown', onPointerDown);
    return () => window.removeEventListener('mousedown', onPointerDown);
  }, [searchOpen, dateOpen, timeOpen, closeSearch]);

  const filteredResults = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items.slice(0, 8);
    return items
      .filter(
        (item) =>
          item.title.toLowerCase().includes(q) ||
          item.subtitle.toLowerCase().includes(q)
      )
      .slice(0, 8);
  }, [items, query]);

  const handleSelectResult = (item: SearchResultItem) => {
    onNavigateSection(item.targetSection);
    closeSearch();
  };

  const handleInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (filteredResults.length === 0) return;
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setSelectedIndex((prev) => (prev + 1) % filteredResults.length);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setSelectedIndex(
        (prev) => (prev - 1 + filteredResults.length) % filteredResults.length
      );
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const chosen = filteredResults[selectedIndex];
      if (chosen) handleSelectResult(chosen);
    }
  };

  const { datePart, timePart } = formatUtilityDateTime(now);

  return (
    <header
      ref={containerRef}
      className="relative z-30 flex h-[45px] w-full shrink-0 items-center justify-between px-[20px] pl-[10px]"
      style={{
        background: 'var(--bg-utility-strip)',
        backdropFilter: 'blur(var(--blur-utility))',
        WebkitBackdropFilter: 'blur(var(--blur-utility))',
      }}
    >
      {/* Leading: NEXUS Identity */}
      <div className="flex items-center">
        <span className="px-[11px] py-[4px] text-[13px] font-extrabold leading-[16px] tracking-[0.02em] text-white">
          NEXUS
        </span>
      </div>

      {/* Trailing: Global Search + Date & Time */}
      <div className="relative flex items-center gap-[6px]">
        <AnimatePresence initial={false}>
          {searchOpen && (
            <motion.div
              initial={{ opacity: 0, width: 0 }}
              animate={{ opacity: 1, width: 240 }}
              exit={{ opacity: 0, width: 0 }}
              transition={{ duration: 0.18, ease: 'easeOut' }}
              className="flex items-center overflow-hidden rounded-full border border-white/15 bg-black/45 px-2.5 py-1"
            >
              <input
                type="text"
                autoFocus
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setSelectedIndex(0);
                }}
                onKeyDown={handleInputKeyDown}
                placeholder="Search tasks, notes… (Ctrl+K)"
                className="w-full bg-transparent text-[12px] text-white placeholder:text-white/45 focus:outline-none"
              />
              {query && (
                <button
                  type="button"
                  onClick={() => {
                    setQuery('');
                    setSelectedIndex(0);
                  }}
                  aria-label="Clear search"
                  className="ml-1 cursor-pointer rounded-full p-0.5 text-white/50 transition-colors duration-150 hover:bg-white/10 hover:text-white active:scale-95 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45"
                >
                  <X className="h-3 w-3" />
                </button>
              )}
            </motion.div>
          )}
        </AnimatePresence>

        <button
          type="button"
          onClick={() => {
            if (searchOpen) closeSearch();
            setDateOpen(false);
            setTimeOpen(false);
            if (!searchOpen) openSearch();
          }}
          aria-label="Global search"
          title="Search (Ctrl+K)"
          className="flex h-[24px] w-[34px] cursor-pointer items-center justify-center rounded-[4px] text-white/90 transition-all duration-150 hover:bg-white/12 hover:text-white active:scale-95 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45"
        >
          <Search className="h-[14px] w-[14px]" strokeWidth={2.2} />
        </button>

        <div className="flex items-center gap-[4px] pl-[5px] text-[13.1px] font-semibold leading-[16px] text-white tabular-nums">
          <button
            type="button"
            onClick={() => {
              setTimeOpen(false);
              if (searchOpen) closeSearch();
              setDateOpen((prev) => !prev);
            }}
            title="Open mini calendar"
            className={`cursor-pointer rounded-[6px] px-1.5 py-1 transition hover:bg-white/12 ${
              dateOpen ? 'bg-white/15' : ''
            }`}
          >
            {datePart}
          </button>
          <button
            type="button"
            onClick={() => {
              setDateOpen(false);
              if (searchOpen) closeSearch();
              setTimeOpen((prev) => !prev);
            }}
            title="Open world clock (UAE, India, Armenia, UK, US)"
            className={`cursor-pointer rounded-[6px] px-1.5 py-1 transition hover:bg-white/12 ${
              timeOpen ? 'bg-white/15' : ''
            }`}
          >
            {timePart}
          </button>
        </div>

        {/* World Clock Popover */}
        <AnimatePresence>
          {timeOpen && <WorldClockPopover />}
        </AnimatePresence>

        {/* Mini Calendar Popover */}
        <AnimatePresence>
          {dateOpen && <MiniCalendarPopover />}
        </AnimatePresence>

        {/* Search Results Dropdown */}
        <AnimatePresence>
          {searchOpen && (
            <motion.div
              initial={{ opacity: 0, y: -4 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -4 }}
              transition={{ duration: 0.15, ease: 'easeOut' }}
              className="nexus-scroll absolute top-[40px] right-0 z-50 max-h-[340px] w-[360px] overflow-y-auto rounded-[18px] p-2 shadow-2xl"
              style={{
                background: 'rgba(16, 22, 31, 0.94)',
                border: '1px solid rgba(255, 255, 255, 0.16)',
                backdropFilter: 'blur(14px)',
                WebkitBackdropFilter: 'blur(14px)',
              }}
            >
              {loading ? (
                <div className="px-3 py-4 text-center text-[12px] text-white/55">
                  Searching workspace…
                </div>
              ) : filteredResults.length === 0 ? (
                <div className="px-3 py-4 text-center text-[12px] text-white/55">
                  {query.trim()
                    ? `No matches for "${query.trim()}"`
                    : 'No items in workspace yet'}
                </div>
              ) : (
                <div className="flex flex-col gap-1">
                  {filteredResults.map((item, idx) => {
                    const Icon = KIND_ICONS[item.kind];
                    const selected = idx === selectedIndex;
                    return (
                      <button
                        key={`${item.kind}-${item.id}`}
                        type="button"
                        onMouseEnter={() => setSelectedIndex(idx)}
                        onClick={() => handleSelectResult(item)}
                        className={`flex w-full cursor-pointer items-center gap-2.5 rounded-[10px] px-2.5 py-2 text-left transition-colors duration-150 ${
                          selected
                            ? 'bg-white/[0.12] text-white'
                            : 'text-white/85 hover:bg-white/[0.07]'
                        }`}
                      >
                        <Icon className="h-4 w-4 shrink-0 text-[#A9BCE1]" />
                        <div className="min-w-0 flex-1">
                          <p className="truncate text-[13px] font-medium">
                            {item.title}
                          </p>
                          <p className="truncate text-[11px] text-white/55">
                            {item.subtitle}
                          </p>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </header>
  );
}
