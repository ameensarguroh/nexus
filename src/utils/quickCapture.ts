import type { PriorityLevel } from '../types/models';

export type CaptureMode = 'auto' | 'task' | 'note' | 'event';
export type ResolvedCaptureKind = 'task' | 'note' | 'event';

export interface QuickCaptureDraft {
  kind: ResolvedCaptureKind;
  title: string;
  date: string | null; // YYYY-MM-DD in local time
  startTime: string | null; // HH:MM in 24h local time
  endTime: string | null; // HH:MM in 24h local time
  allDay: boolean;
  priority: PriorityLevel;
  location: string;
  description: string;
  uncertain: boolean;
  uncertaintyReason?: string;
}

export type QuickCaptureParseResult =
  | {
      status: 'draft';
      draft: QuickCaptureDraft;
    }
  | {
      status: 'conversation_hint';
      message: string;
    }
  | {
      status: 'clarification';
      message: string;
    };

const MONTHS: Record<string, number> = {
  jan: 0,
  january: 0,
  feb: 1,
  february: 1,
  mar: 2,
  march: 2,
  apr: 3,
  april: 3,
  may: 4,
  jun: 5,
  june: 5,
  jul: 6,
  july: 6,
  aug: 7,
  august: 7,
  sep: 8,
  sept: 8,
  september: 8,
  oct: 9,
  october: 9,
  nov: 10,
  november: 10,
  dec: 11,
  december: 11,
};

const WEEKDAYS: Record<string, number> = {
  sunday: 0,
  sun: 0,
  monday: 1,
  mon: 1,
  tuesday: 2,
  tue: 2,
  tues: 2,
  wednesday: 3,
  wed: 3,
  thursday: 4,
  thu: 4,
  thurs: 4,
  friday: 5,
  fri: 5,
  saturday: 6,
  sat: 6,
};

function pad2(n: number): string {
  return String(n).padStart(2, '0');
}

export function formatLocalDateKey(d: Date): string {
  return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
}

function isValidCalendarDate(year: number, monthIndex: number, day: number): boolean {
  const probe = new Date(year, monthIndex, day);
  return (
    probe.getFullYear() === year &&
    probe.getMonth() === monthIndex &&
    probe.getDate() === day
  );
}

function toTitleCase(text: string): string {
  const minor = new Set(['a', 'an', 'and', 'as', 'at', 'by', 'for', 'in', 'of', 'on', 'or', 'the', 'to', 'with']);
  return text
    .split(/\s+/)
    .filter(Boolean)
    .map((word, idx) => {
      if (word === word.toUpperCase() && word.length >= 2) return word; // preserve acronyms like AI, OS, Q2
      const lower = word.toLowerCase();
      if (idx > 0 && minor.has(lower)) return lower;
      return lower.charAt(0).toUpperCase() + lower.slice(1);
    })
    .join(' ');
}

function isQuestionOrConversation(trimmed: string): boolean {
  if (trimmed.endsWith('?')) return true;
  return /^(what|why|how|when|where|who|which|can you|could you|would you|should i|tell me|explain|brainstorm|suggest|give me ideas)\b/i.test(
    trimmed
  );
}

function detectIntent(
  body: string,
  overrideMode: CaptureMode
): { kind: ResolvedCaptureKind; uncertain: boolean; reason?: string } {
  if (overrideMode !== 'auto') {
    return { kind: overrideMode, uncertain: false };
  }

  if (
    /^(save\s+(this\s+)?idea|note\s+that|write\s+down|jot\s+down|idea)\b/i.test(
      body
    )
  ) {
    return { kind: 'note', uncertain: false };
  }

  if (
    /^(create|add|schedule|book|plan)\s+(an?\s+)?(event|meeting|appointment|call|session|reminder)\b/i.test(
      body
    ) ||
    /\b(event\s+on|meeting\s+with|appointment\s+with|birthday\s+party)\b/i.test(
      body
    )
  ) {
    return { kind: 'event', uncertain: false };
  }

  if (
    /^(remind\s+me\s+to|i\s+need\s+to|need\s+to|todo|to-do|remember\s+to|finish|submit|complete|prepare\s+for)\b/i.test(
      body
    )
  ) {
    return { kind: 'task', uncertain: false };
  }

  return {
    kind: 'task',
    uncertain: true,
    reason: 'Auto-detected as Task — review or switch type before saving.',
  };
}

function parse24HourTime(
  hourRaw: string,
  minRaw: string | undefined,
  meridiemRaw: string | undefined
): string | null {
  let hours = Number.parseInt(hourRaw, 10);
  const mins = minRaw ? Number.parseInt(minRaw, 10) : 0;
  if (Number.isNaN(hours) || Number.isNaN(mins) || mins < 0 || mins > 59) {
    return null;
  }

  if (meridiemRaw) {
    const m = meridiemRaw.toLowerCase();
    if (hours < 1 || hours > 12) return null;
    if (m === 'pm' && hours !== 12) hours += 12;
    if (m === 'am' && hours === 12) hours = 0;
  } else if (hours < 0 || hours > 23) {
    return null;
  }

  return `${pad2(hours)}:${pad2(mins)}`;
}

export type UnifiedRouteResult =
  | { route: 'ai_chat'; prompt: string }
  | { route: 'quick_capture'; result: QuickCaptureParseResult };

/**
 * Determines whether unified bottom-bar input should go to Quick Capture
 * (explicit create/save/schedule/remind intent) or default to AI Assistant chat.
 */
export function routeUnifiedInput(
  rawInput: string,
  overrideMode: CaptureMode = 'auto',
  referenceNow: Date = new Date()
): UnifiedRouteResult {
  const trimmed = rawInput.trim();
  if (!trimmed) {
    return {
      route: 'quick_capture',
      result: {
        status: 'clarification',
        message: 'Please enter a message or command.',
      },
    };
  }

  if (overrideMode !== 'auto') {
    return {
      route: 'quick_capture',
      result: parseQuickCapture(trimmed, overrideMode, referenceNow),
    };
  }

  const isExplicitCapture =
    /^(task|note|event)\s*:/i.test(trimmed) ||
    /^(?:please\s+)?remind\s+me\s+to\b/i.test(trimmed) ||
    /^(?:please\s+)?(?:create|add)\s+(?:a\s+|an\s+)?(?:task|event|note)\b/i.test(
      trimmed
    ) ||
    /^(?:please\s+)?(?:schedule|book)\s+(?:a\s+|an\s+)?(?:meeting|event|appointment)\b/i.test(
      trimmed
    ) ||
    /^(?:please\s+)?(?:save\s+(?:this\s+)?idea|save\s+(?:a\s+)?note|note\s+that|jot\s+down)\b/i.test(
      trimmed
    );

  if (!isExplicitCapture) {
    return { route: 'ai_chat', prompt: trimmed };
  }

  return {
    route: 'quick_capture',
    result: parseQuickCapture(trimmed, 'auto', referenceNow),
  };
}

export function parseQuickCapture(
  rawInput: string,
  overrideMode: CaptureMode = 'auto',
  referenceNow: Date = new Date()
): QuickCaptureParseResult {
  const trimmed = rawInput.trim();
  if (!trimmed) {
    return {
      status: 'clarification',
      message: 'Please enter something to capture.',
    };
  }

  // Check explicit prefix ("task:", "note:", "event:")
  let effectiveMode: CaptureMode = overrideMode;
  let working = trimmed;
  const prefixMatch = trimmed.match(/^(task|note|event)\s*:\s*(.*)$/i);
  if (prefixMatch) {
    effectiveMode = prefixMatch[1].toLowerCase() as ResolvedCaptureKind;
    working = prefixMatch[2].trim();
  } else if (overrideMode === 'auto' && isQuestionOrConversation(trimmed)) {
    return {
      status: 'conversation_hint',
      message:
        'This looks like a question for Ask NEXUS (coming in Milestone 3A-3), not a Quick Capture item.',
    };
  }

  if (!working) {
    return {
      status: 'clarification',
      message: 'Please include a title or details to capture.',
    };
  }

  const intentInfo = detectIntent(working, effectiveMode);
  const kind = intentInfo.kind;

  // Strip trailing sentence punctuation
  working = working.replace(/[.!]+$/, '').trim();

  // 1. Extract priority phrases
  let priority: PriorityLevel = 'normal';
  const priorityPatterns: { regex: RegExp; level: PriorityLevel }[] = [
    {
      regex:
        /(?:,?\s*\band\s+(?:it'?s|its|it\s+is)\s+urgent\b|\b(?:it'?s|its)\s+urgent\b|\burgent\b|\bhigh\s+priority\b)/gi,
      level: 'high',
    },
    { regex: /\blow\s+priority\b/gi, level: 'low' },
  ];
  for (const p of priorityPatterns) {
    if (p.regex.test(working)) {
      priority = p.level;
      working = working.replace(p.regex, ' ').trim();
    }
  }

  // 2. Extract date (explicit Month Day / Day Month / YYYY-MM-DD / weekday / today / tomorrow)
  let extractedDate: string | null = null;
  const todayStart = new Date(
    referenceNow.getFullYear(),
    referenceNow.getMonth(),
    referenceNow.getDate()
  );

  // 2a. Explicit ISO YYYY-MM-DD
  const isoMatch = working.match(/\b(?:on\s+)?(\d{4})-(\d{2})-(\d{2})\b/i);
  if (isoMatch) {
    const y = Number.parseInt(isoMatch[1], 10);
    const m = Number.parseInt(isoMatch[2], 10) - 1;
    const d = Number.parseInt(isoMatch[3], 10);
    if (!isValidCalendarDate(y, m, d)) {
      return {
        status: 'clarification',
        message: `Invalid date "${isoMatch[1]}-${isoMatch[2]}-${isoMatch[3]}". Please check the calendar date.`,
      };
    }
    extractedDate = `${y}-${pad2(m + 1)}-${pad2(d)}`;
    working = working.replace(isoMatch[0], ' ').trim();
  }

  // 2b. Explicit "17 December [2026]" or "December 17 [2026]"
  if (!extractedDate) {
    const monthNames = Object.keys(MONTHS).join('|');
    const dmyRegex = new RegExp(
      `\\b(?:on\\s+)?(\\d{1,2})(?:st|nd|rd|th)?\\s+(${monthNames})(?:\\s+(\\d{4}))?\\b`,
      'i'
    );
    const mdyRegex = new RegExp(
      `\\b(?:on\\s+)?(${monthNames})\\s+(\\d{1,2})(?:st|nd|rd|th)?(?:,?\\s+(\\d{4}))?\\b`,
      'i'
    );

    const dmyMatch = working.match(dmyRegex);
    const mdyMatch = !dmyMatch ? working.match(mdyRegex) : null;

    if (dmyMatch) {
      const day = Number.parseInt(dmyMatch[1], 10);
      const monthIdx = MONTHS[dmyMatch[2].toLowerCase()];
      const explicitYear = dmyMatch[3]
        ? Number.parseInt(dmyMatch[3], 10)
        : null;
      let year = explicitYear ?? referenceNow.getFullYear();

      if (!isValidCalendarDate(year, monthIdx, day)) {
        return {
          status: 'clarification',
          message: `Invalid date "${dmyMatch[1]} ${dmyMatch[2]}". Please provide a valid calendar date.`,
        };
      }

      if (!explicitYear) {
        const candidate = new Date(year, monthIdx, day);
        if (candidate.getTime() < todayStart.getTime()) {
          year += 1;
        }
      }

      extractedDate = formatLocalDateKey(new Date(year, monthIdx, day));
      working = working.replace(dmyMatch[0], ' ').trim();
    } else if (mdyMatch) {
      const monthIdx = MONTHS[mdyMatch[1].toLowerCase()];
      const day = Number.parseInt(mdyMatch[2], 10);
      const explicitYear = mdyMatch[3]
        ? Number.parseInt(mdyMatch[3], 10)
        : null;
      let year = explicitYear ?? referenceNow.getFullYear();

      if (!isValidCalendarDate(year, monthIdx, day)) {
        return {
          status: 'clarification',
          message: `Invalid date "${mdyMatch[1]} ${mdyMatch[2]}". Please provide a valid calendar date.`,
        };
      }

      if (!explicitYear) {
        const candidate = new Date(year, monthIdx, day);
        if (candidate.getTime() < todayStart.getTime()) {
          year += 1;
        }
      }

      extractedDate = formatLocalDateKey(new Date(year, monthIdx, day));
      working = working.replace(mdyMatch[0], ' ').trim();
    }
  }

  // 2c. Relative days: tomorrow / today
  if (!extractedDate) {
    if (/\btomorrow\b/i.test(working)) {
      const d = new Date(todayStart);
      d.setDate(d.getDate() + 1);
      extractedDate = formatLocalDateKey(d);
      working = working.replace(/\b(?:on\s+)?tomorrow\b/gi, ' ').trim();
    } else if (/\btoday\b/i.test(working)) {
      extractedDate = formatLocalDateKey(todayStart);
      working = working.replace(/\b(?:on\s+)?today\b/gi, ' ').trim();
    }
  }

  // 2d. Weekday names: "next Friday", "this Monday", "on Friday"
  if (!extractedDate) {
    const dayNames = Object.keys(WEEKDAYS).join('|');
    const weekdayRegex = new RegExp(
      `\\b(?:(this|next|on)\\s+)?(${dayNames})\\b`,
      'i'
    );
    const wdMatch = working.match(weekdayRegex);
    if (wdMatch) {
      const modifier = wdMatch[1]?.toLowerCase();
      const targetDow = WEEKDAYS[wdMatch[2].toLowerCase()];
      const currentDow = todayStart.getDay();
      let delta = (targetDow - currentDow + 7) % 7;

      if (modifier === 'next') {
        delta = delta === 0 ? 7 : delta + 7;
      } else if (delta === 0 && modifier !== 'this') {
        delta = 7;
      }

      const d = new Date(todayStart);
      d.setDate(d.getDate() + delta);
      extractedDate = formatLocalDateKey(d);
      working = working.replace(wdMatch[0], ' ').trim();
    }
  }

  // 3. Extract time range or single time (e.g., "from 3 PM to 4 PM" or "at 5 PM" or "at 14:30")
  let startTime: string | null = null;
  let endTime: string | null = null;

  const rangeMatch = working.match(
    /\b(?:from\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)?\s*(?:to|-)\s*(\d{1,2})(?::(\d{2}))?\s*(am|pm)\b/i
  );
  if (rangeMatch) {
    const endMeridiem = rangeMatch[6];
    const startMeridiem = rangeMatch[3] ?? endMeridiem;
    const s = parse24HourTime(rangeMatch[1], rangeMatch[2], startMeridiem);
    const e = parse24HourTime(rangeMatch[4], rangeMatch[5], endMeridiem);
    if (!s || !e || e < s) {
      return {
        status: 'clarification',
        message: 'Could not understand that time range. Try e.g. "from 3 PM to 4 PM".',
      };
    }
    startTime = s;
    endTime = e;
    working = working.replace(rangeMatch[0], ' ').trim();
  } else {
    const amPmMatch = working.match(
      /\b(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)\b/i
    );
    const time24Match = !amPmMatch
      ? working.match(/\b(?:at\s+)?([01]?\d|2[0-3]):([0-5]\d)\b/i)
      : null;

    if (amPmMatch) {
      const parsed = parse24HourTime(
        amPmMatch[1],
        amPmMatch[2],
        amPmMatch[3]
      );
      if (!parsed) {
        return {
          status: 'clarification',
          message: `Invalid time "${amPmMatch[0]}".`,
        };
      }
      startTime = parsed;
      working = working.replace(amPmMatch[0], ' ').trim();
    } else if (time24Match) {
      const parsed = parse24HourTime(
        time24Match[1],
        time24Match[2],
        undefined
      );
      if (!parsed) {
        return {
          status: 'clarification',
          message: `Invalid time "${time24Match[0]}".`,
        };
      }
      startTime = parsed;
      working = working.replace(time24Match[0], ' ').trim();
    }
  }

  // If a time was given without a date, default to today
  if (startTime && !extractedDate) {
    extractedDate = formatLocalDateKey(todayStart);
  }

  // 4. Strip natural-language command boilerplate to get a clean title
  const boilerplatePatterns = [
    /^(?:please\s+)?(?:create|add|schedule|book|plan)\s+(?:an?\s+)?(?:event|reminder)\b/i,
    /^(?:please\s+)?(?:create|add|schedule|book|plan)\s+(?:a\s+|an\s+)?(?=(?:meeting|appointment|call|session)\b)/i,
    /^(?:please\s+)?(?:schedule|book)\s+(?:a\s+|an\s+)?/i,
    /^(?:please\s+)?remind\s+me\s+to\b/i,
    /^(?:i\s+)?need\s+to\b/i,
    /^(?:please\s+)?save\s+(?:this\s+)?idea\s*:?\s*/i,
    /^(?:please\s+)?(?:note\s+that|write\s+down|jot\s+down)\s*:?\s*/i,
    /^(?:remember\s+to)\b/i,
  ];

  for (const pat of boilerplatePatterns) {
    working = working.replace(pat, ' ').trim();
  }

  // Clean leading/trailing connector words ("for", "as", "about", "on", "at", "a")
  working = working
    .replace(/^(?:for|as|about|to|on|at)\s+/i, '')
    .replace(/\s+(?:for|as|on|at|and)$/i, '')
    .replace(/\s{2,}/g, ' ')
    .trim();

  if (!working) {
    return {
      status: 'clarification',
      message: `Please include a clear title for this ${kind}.`,
    };
  }

  // Capitalize cleanly for tasks/events; keep natural sentence case for notes
  const cleanTitle =
    kind === 'note'
      ? working.charAt(0).toUpperCase() + working.slice(1)
      : toTitleCase(working);

  // Event without a date requires clarification
  if (kind === 'event' && !extractedDate) {
    return {
      status: 'clarification',
      message:
        'Please include a date for this event (e.g., "on 17 December" or "tomorrow at 3 PM").',
    };
  }

  const allDay = kind === 'event' && extractedDate !== null && startTime === null;

  return {
    status: 'draft',
    draft: {
      kind,
      title: cleanTitle,
      date: extractedDate,
      startTime,
      endTime,
      allDay,
      priority,
      location: '',
      description: '',
      uncertain: intentInfo.uncertain,
      uncertaintyReason: intentInfo.reason,
    },
  };
}
