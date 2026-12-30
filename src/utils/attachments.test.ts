import test from 'node:test';
import assert from 'node:assert/strict';
import { processAttachmentFile } from './attachments.ts';

test('extracts text from supported TXT/MD/CSV files', async () => {
  const res = await processAttachmentFile({
    name: 'notes.md',
    size: 24,
    text: async () => '# Heading\nTask list item',
    arrayBuffer: async () => new ArrayBuffer(0),
  });
  assert.equal(res.error, undefined);
  assert.equal(res.attachment?.name, 'notes.md');
  assert.equal(res.attachment?.textContent, '# Heading\nTask list item');
});

test('rejects unsupported file formats clearly', async () => {
  const res = await processAttachmentFile({
    name: 'script.exe',
    size: 1024,
    text: async () => '',
    arrayBuffer: async () => new ArrayBuffer(0),
  });
  assert.ok(res.error?.includes('Unsupported file type'));
  assert.equal(res.attachment, undefined);
});

test('rejects oversized files (> 5 MB)', async () => {
  const res = await processAttachmentFile({
    name: 'huge.txt',
    size: 6 * 1024 * 1024,
    text: async () => '',
    arrayBuffer: async () => new ArrayBuffer(0),
  });
  assert.ok(res.error?.includes('5 MB limit'));
});

test('marks image attachments honestly as text-only model limitation', async () => {
  const res = await processAttachmentFile({
    name: 'diagram.png',
    size: 2048,
    text: async () => '',
    arrayBuffer: async () => new ArrayBuffer(0),
  });
  assert.equal(res.error, undefined);
  assert.ok(res.attachment?.note.includes('text-only'));
});
