// Reads only DateTimeOriginal (and OffsetTimeOriginal) from the EXIF block of a JPEG or HEIC.
// Nothing else is read or kept: the photo is re-encoded without any metadata (ADR 0016, Decision 5).

const TAG_EXIF_IFD = 0x8769;
const TAG_DATE_TIME_ORIGINAL = 0x9003;
const TAG_OFFSET_TIME_ORIGINAL = 0x9011;
const TYPE_ASCII = 2;
const TYPE_LONG = 4;
const ENTRY_SIZE = 12;
const MAX_ENTRIES = 512;
const MIN_YEAR = 2000;
const BRASILIA_OFFSET = "-03:00";

const EXIF_MARKER = [0x45, 0x78, 0x69, 0x66, 0x00, 0x00];

type Reader = { view: DataView; start: number; little: boolean };

function inBounds(reader: Reader, offset: number, length: number): boolean {
  return offset >= 0 && length >= 0 && reader.start + offset + length <= reader.view.byteLength;
}

function u16(reader: Reader, offset: number): number | null {
  return inBounds(reader, offset, 2) ? reader.view.getUint16(reader.start + offset, reader.little) : null;
}

function u32(reader: Reader, offset: number): number | null {
  return inBounds(reader, offset, 4) ? reader.view.getUint32(reader.start + offset, reader.little) : null;
}

function ascii(reader: Reader, offset: number, count: number): string | null {
  if (count < 1 || count > 64 || !inBounds(reader, offset, count)) return null;
  let text = "";
  for (let index = 0; index < count; index += 1) {
    const code = reader.view.getUint8(reader.start + offset + index);
    if (code === 0) break;
    text += String.fromCharCode(code);
  }
  return text;
}

type Entry = { type: number; count: number; valueOffset: number };

function findEntries(reader: Reader, ifdOffset: number, wanted: ReadonlySet<number>): Map<number, Entry> {
  const found = new Map<number, Entry>();
  const count = u16(reader, ifdOffset);
  if (count === null || count > MAX_ENTRIES) return found;
  for (let index = 0; index < count; index += 1) {
    const base = ifdOffset + 2 + index * ENTRY_SIZE;
    const tag = u16(reader, base);
    const type = u16(reader, base + 2);
    const items = u32(reader, base + 4);
    if (tag === null || type === null || items === null) break;
    if (wanted.has(tag)) found.set(tag, { type, count: items, valueOffset: base + 8 });
  }
  return found;
}

function textOf(reader: Reader, entry: Entry | undefined): string | null {
  if (!entry || entry.type !== TYPE_ASCII) return null;
  if (entry.count <= 4) return ascii(reader, entry.valueOffset, entry.count);
  const pointer = u32(reader, entry.valueOffset);
  return pointer === null ? null : ascii(reader, pointer, entry.count);
}

function parseTiff(view: DataView, start: number): string | null {
  if (start + 8 > view.byteLength) return null;
  const order = view.getUint16(start, false);
  if (order !== 0x4949 && order !== 0x4d4d) return null;
  const reader: Reader = { view, start, little: order === 0x4949 };
  if (u16(reader, 2) !== 42) return null;
  const ifd0 = u32(reader, 4);
  if (ifd0 === null) return null;
  const pointer = findEntries(reader, ifd0, new Set([TAG_EXIF_IFD])).get(TAG_EXIF_IFD);
  if (!pointer || pointer.type !== TYPE_LONG) return null;
  const exifIfd = u32(reader, pointer.valueOffset);
  if (exifIfd === null) return null;
  const entries = findEntries(reader, exifIfd, new Set([TAG_DATE_TIME_ORIGINAL, TAG_OFFSET_TIME_ORIGINAL]));
  const taken = textOf(reader, entries.get(TAG_DATE_TIME_ORIGINAL));
  if (!taken) return null;
  const match = /^(\d{4}):(\d{2}):(\d{2}) (\d{2}):(\d{2}):(\d{2})$/.exec(taken.trim());
  if (!match) return null;
  const offsetText = textOf(reader, entries.get(TAG_OFFSET_TIME_ORIGINAL))?.trim() ?? "";
  const offset = /^[+-]\d{2}:\d{2}$/.test(offsetText) ? offsetText : BRASILIA_OFFSET;
  const [, year, month, day, hour, minute, second] = match;
  return `${year}-${month}-${day}T${hour}:${minute}:${second}${offset}`;
}

function matchesAt(bytes: Uint8Array, at: number, pattern: readonly number[]): boolean {
  if (at + pattern.length > bytes.length) return false;
  return pattern.every((value, index) => bytes[at + index] === value);
}

function exifBlockStarts(bytes: Uint8Array): number[] {
  const starts: number[] = [];
  if (bytes[0] === 0xff && bytes[1] === 0xd8) {
    let at = 2;
    while (at + 4 <= bytes.length && bytes[at] === 0xff) {
      const marker = bytes[at + 1];
      if (marker === 0xda || marker === 0xd9) break;
      const length = (bytes[at + 2] << 8) | bytes[at + 3];
      if (marker === 0xe1 && matchesAt(bytes, at + 4, EXIF_MARKER)) starts.push(at + 10);
      at += 2 + length;
    }
    return starts;
  }
  for (let at = 0; at + 10 <= bytes.length && starts.length < 8; at += 1) {
    if (bytes[at] === 0x45 && matchesAt(bytes, at, EXIF_MARKER)) starts.push(at + 6);
  }
  return starts;
}

export function isPlausibleCaptureDate(iso: string, now: Date = new Date()): boolean {
  const time = Date.parse(iso);
  if (Number.isNaN(time)) return false;
  return new Date(time).getUTCFullYear() >= MIN_YEAR && time <= now.getTime();
}

export function captureDateFromBytes(buffer: ArrayBuffer, now: Date = new Date()): string | null {
  const bytes = new Uint8Array(buffer);
  const view = new DataView(buffer);
  for (const start of exifBlockStarts(bytes)) {
    const taken = parseTiff(view, start);
    if (taken && isPlausibleCaptureDate(taken, now)) return taken;
  }
  return null;
}

export async function readCaptureDate(file: Blob): Promise<string | null> {
  try {
    return captureDateFromBytes(await file.arrayBuffer());
  } catch {
    return null;
  }
}
