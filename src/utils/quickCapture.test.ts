import test from 'node:test';
import assert from 'node:assert/strict';
import { parseQuickCapture, routeUnifiedInput } from './quickCapture.ts';

// Fixed reference: Wed Dec 16, 2026 04:40 local
const REF_NOW = new Date(2026, 11, 16, 4, 40, 0);

test('1. Event on explicit date without time preserves all-day & clean title', () => {
  const res = parseQuickCapture(
    'Create an event on 17 December for birthday cake making.',
    'auto',
    REF_NOW
  );
  assert.equal(res.status, 'draft');
  assert.equal(res.draft.kind, 'event');
  assert.equal(res.draft.title, 'Birthday Cake Making');
  assert.equal(res.draft.date, '2026-12-17');
  assert.equal(res.draft.startTime, null);
  assert.equal(res.draft.allDay, true);
});

test('1b. Urgent event on 17 December extracts clean title, date, and high priority', () => {
  const res = parseQuickCapture(
    'create an event on 17 december as birthday cake making and its urgent',
    'auto',
    REF_NOW
  );
  assert.equal(res.status, 'draft');
  assert.equal(res.draft.kind, 'event');
  assert.equal(res.draft.title, 'Birthday Cake Making');
  assert.equal(res.draft.date, '2026-12-17');
  assert.equal(res.draft.priority, 'high');
  assert.equal(res.draft.allDay, true);
});

test('2. Task reminder tomorrow at 5 PM', () => {
  const res = parseQuickCapture(
    'Remind me to submit my assignment tomorrow at 5 PM.',
    'auto',
    REF_NOW
  );
  assert.equal(res.status, 'draft');
  assert.equal(res.draft.kind, 'task');
  assert.equal(res.draft.title, 'Submit My Assignment');
  assert.equal(res.draft.date, '2026-12-17');
  assert.equal(res.draft.startTime, '17:00');
});

test('3. Save idea as note', () => {
  const res = parseQuickCapture(
    'Save this idea: start a small AI automation agency.',
    'auto',
    REF_NOW
  );
  assert.equal(res.status, 'draft');
  assert.equal(res.draft.kind, 'note');
  assert.equal(res.draft.title, 'Start a small AI automation agency');
});

test('4. Schedule meeting with Rahul next Friday at 3 PM', () => {
  // Dec 16, 2026 is Wednesday -> this Friday is Dec 18 -> next Friday is Dec 25
  const res = parseQuickCapture(
    'Schedule a meeting with Rahul next Friday at 3 PM.',
    'auto',
    REF_NOW
  );
  assert.equal(res.status, 'draft');
  assert.equal(res.draft.kind, 'event');
  assert.equal(res.draft.title, 'Meeting with Rahul');
  assert.equal(res.draft.date, '2026-12-25');
  assert.equal(res.draft.startTime, '15:00');
  assert.equal(res.draft.allDay, false);
});

test('5. I need to prepare for my exam tomorrow -> task, not event', () => {
  const res = parseQuickCapture(
    'I need to prepare for my exam tomorrow.',
    'auto',
    REF_NOW
  );
  assert.equal(res.status, 'draft');
  assert.equal(res.draft.kind, 'task');
  assert.equal(res.draft.title, 'Prepare for My Exam');
  assert.equal(res.draft.date, '2026-12-17');
  assert.equal(res.draft.startTime, null);
});

test('6. Conversational question is not captured as a task', () => {
  const res = parseQuickCapture(
    'What are some good business ideas?',
    'auto',
    REF_NOW
  );
  assert.equal(res.status, 'conversation_hint');
});

test('Year boundary and invalid date handling', () => {
  const jan = parseQuickCapture(
    'Create an event on 5 January for team kickoff',
    'auto',
    REF_NOW
  );
  assert.equal(jan.status, 'draft');
  assert.equal(jan.draft.date, '2027-01-05');
  assert.equal(jan.draft.title, 'Team Kickoff');

  const invalid = parseQuickCapture(
    'Create an event on 31 February for party',
    'auto',
    REF_NOW
  );
  assert.equal(invalid.status, 'clarification');
});

test('Unified routing defaults to AI chat and only routes explicit actions to Quick Capture', () => {
  const aiCases = [
    'Hello NEXUS',
    'How are you?',
    'Give me five business ideas',
    'What tasks are due today?',
    'I am thinking about starting an agency',
    'Explain machine learning',
  ];
  for (const input of aiCases) {
    const r = routeUnifiedInput(input, 'auto', REF_NOW);
    assert.equal(r.route, 'ai_chat', `Expected ai_chat for: ${input}`);
  }

  const rTask = routeUnifiedInput(
    'Remind me to submit my assignment tomorrow',
    'auto',
    REF_NOW
  );
  assert.equal(rTask.route, 'quick_capture');
  assert.equal(rTask.result.status, 'draft');
  assert.equal(rTask.result.draft.kind, 'task');

  const rEvent = routeUnifiedInput(
    'Schedule a meeting tomorrow at 3 PM',
    'auto',
    REF_NOW
  );
  assert.equal(rEvent.route, 'quick_capture');
  assert.equal(rEvent.result.status, 'draft');
  assert.equal(rEvent.result.draft.kind, 'event');
  assert.equal(rEvent.result.draft.startTime, '15:00');

  const rNote = routeUnifiedInput(
    'Save this idea: build an AI dashboard',
    'auto',
    REF_NOW
  );
  assert.equal(rNote.route, 'quick_capture');
  assert.equal(rNote.result.status, 'draft');
  assert.equal(rNote.result.draft.kind, 'note');
});
