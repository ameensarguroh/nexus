import test from 'node:test';
import assert from 'node:assert/strict';
import { copyTextToClipboard } from './clipboard.ts';

function withMockClipboard(writeImpl: (text: string) => Promise<void>) {
  const originalDescriptor = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
  Object.defineProperty(globalThis, 'navigator', {
    configurable: true,
    value: {
      clipboard: {
        writeText: writeImpl,
      },
    },
  });
  return () => {
    if (originalDescriptor) {
      Object.defineProperty(globalThis, 'navigator', originalDescriptor);
    } else {
      delete (globalThis as Record<string, unknown>).navigator;
    }
  };
}

test('copies user message verbatim without timestamps or labels', async () => {
  let copied = '';
  const restore = withMockClipboard(async (text) => {
    copied = text;
  });
  try {
    const ok = await copyTextToClipboard('Remind me to cook dinner today at 7 PM');
    assert.equal(ok, true);
    assert.equal(copied, 'Remind me to cook dinner today at 7 PM');
  } finally {
    restore();
  }
});

test('copies multiline assistant message preserving line breaks and lists', async () => {
  let copied = '';
  const restore = withMockClipboard(async (text) => {
    copied = text;
  });
  try {
    const multiline = [
      'Here is your Tuesday schedule:',
      '- 10:00 AM — Standup',
      '- 2:00 PM — Design Sync',
      '',
      'You are free after 3:00 PM.',
    ].join('\n');

    const ok = await copyTextToClipboard(multiline);
    assert.equal(ok, true);
    assert.equal(copied, multiline);
  } finally {
    restore();
  }
});

test('handles clipboard errors gracefully without throwing', async () => {
  const restore = withMockClipboard(async () => {
    throw new Error('Clipboard permission denied');
  });
  try {
    const ok = await copyTextToClipboard('Test message');
    assert.equal(ok, false);
  } finally {
    restore();
  }
});
