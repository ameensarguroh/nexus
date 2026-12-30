export interface ComposerAttachment {
  id: string;
  name: string;
  ext: string;
  sizeBytes: number;
  textContent?: string;
  note: string;
}

export const TEXT_ATTACHMENT_EXTS = new Set(['txt', 'md', 'csv', 'json', 'log']);
export const OFFICE_ZIP_EXTS = new Set(['docx', 'xlsx']);
export const IMAGE_ATTACHMENT_EXTS = new Set(['png', 'jpg', 'jpeg', 'webp']);
export const SUPPORTED_ATTACHMENT_EXTS = new Set([
  ...TEXT_ATTACHMENT_EXTS,
  ...OFFICE_ZIP_EXTS,
  ...IMAGE_ATTACHMENT_EXTS,
  'pdf',
]);
export const MAX_ATTACHMENT_BYTES = 5 * 1024 * 1024;
export const MAX_ATTACHMENT_CHARS = 4000;

function stripXmlTags(xml: string): string {
  return xml
    .replace(/<\/w:p>/g, '\n')
    .replace(/<\/t>/g, ' ')
    .replace(/<[^>]+>/g, '')
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/[ \t]+\n/g, '\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

async function inflateRaw(compressed: Uint8Array): Promise<Uint8Array> {
  if (typeof DecompressionStream === 'undefined') {
    throw new Error('DecompressionStream unavailable');
  }
  const ds = new DecompressionStream('deflate-raw');
  const writer = ds.writable.getWriter();
  await writer.write(new Uint8Array(compressed));
  await writer.close();
  const ab = await new Response(ds.readable).arrayBuffer();
  return new Uint8Array(ab);
}

/**
 * Minimal ZIP entry extractor for local `.docx` (`word/document.xml`) and
 * `.xlsx` (`xl/sharedStrings.xml`) text extraction without external deps.
 */
async function extractZipXmlText(
  bytes: Uint8Array,
  targetPath: string
): Promise<string | null> {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let offset = 0;

  while (offset + 30 <= bytes.length) {
    const sig = view.getUint32(offset, true);
    if (sig !== 0x04034b50) break;

    const method = view.getUint16(offset + 8, true);
    const compSize = view.getUint32(offset + 18, true);
    const nameLen = view.getUint16(offset + 26, true);
    const extraLen = view.getUint16(offset + 28, true);
    const nameStart = offset + 30;
    const dataStart = nameStart + nameLen + extraLen;

    if (dataStart + compSize > bytes.length) break;

    const entryName = new TextDecoder().decode(
      bytes.slice(nameStart, nameStart + nameLen)
    );
    const payload = bytes.slice(dataStart, dataStart + compSize);

    if (entryName === targetPath) {
      let rawXmlBytes: Uint8Array;
      if (method === 0) {
        rawXmlBytes = payload;
      } else if (method === 8) {
        rawXmlBytes = await inflateRaw(payload);
      } else {
        return null;
      }
      const xmlText = new TextDecoder().decode(rawXmlBytes);
      return stripXmlTags(xmlText);
    }

    offset = dataStart + compSize;
  }
  return null;
}

export async function processAttachmentFile(
  file: Pick<File, 'name' | 'size' | 'text' | 'arrayBuffer'>
): Promise<{ attachment?: ComposerAttachment; error?: string }> {
  const ext = file.name.split('.').pop()?.toLowerCase() ?? '';
  if (!SUPPORTED_ATTACHMENT_EXTS.has(ext)) {
    return { error: `Unsupported file type ".${ext || 'unknown'}"` };
  }
  if (file.size > MAX_ATTACHMENT_BYTES) {
    return { error: `"${file.name}" exceeds the 5 MB limit` };
  }

  if (TEXT_ATTACHMENT_EXTS.has(ext)) {
    try {
      const rawText = await file.text();
      const clipped = rawText.slice(0, MAX_ATTACHMENT_CHARS);
      return {
        attachment: {
          id: `${file.name}-${Date.now()}-${Math.random()}`,
          name: file.name,
          ext,
          sizeBytes: file.size,
          textContent: clipped,
          note:
            rawText.length > MAX_ATTACHMENT_CHARS
              ? `Text extracted (first ${MAX_ATTACHMENT_CHARS} chars)`
              : 'Text extracted locally',
        },
      };
    } catch {
      return { error: `Failed to read "${file.name}"` };
    }
  }

  if (OFFICE_ZIP_EXTS.has(ext)) {
    try {
      const buf = await file.arrayBuffer();
      const target =
        ext === 'docx' ? 'word/document.xml' : 'xl/sharedStrings.xml';
      const extracted = await extractZipXmlText(new Uint8Array(buf), target);
      if (extracted && extracted.length > 0) {
        const clipped = extracted.slice(0, MAX_ATTACHMENT_CHARS);
        return {
          attachment: {
            id: `${file.name}-${Date.now()}-${Math.random()}`,
            name: file.name,
            ext,
            sizeBytes: file.size,
            textContent: clipped,
            note: `${ext.toUpperCase()} text extracted locally`,
          },
        };
      }
      return {
        attachment: {
          id: `${file.name}-${Date.now()}-${Math.random()}`,
          name: file.name,
          ext,
          sizeBytes: file.size,
          note: `${ext.toUpperCase()} attached (no readable text found)`,
        },
      };
    } catch {
      return { error: `Failed to extract text from "${file.name}"` };
    }
  }

  const isImage = IMAGE_ATTACHMENT_EXTS.has(ext);
  return {
    attachment: {
      id: `${file.name}-${Date.now()}-${Math.random()}`,
      name: file.name,
      ext,
      sizeBytes: file.size,
      note: isImage
        ? 'Image attached (metadata only)'
        : 'PDF attached (metadata only — paste or attach TXT/MD/DOCX for full text)',
    },
  };
}
