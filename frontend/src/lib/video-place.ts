const BOX = { moov: 0x6d6f6f76, trak: 0x7472616b, udta: 0x75647461, meta: 0x6d657461, free: 0x66726565 };
const HOLDERS: readonly number[] = [BOX.moov, BOX.trak];
const PLACES: readonly number[] = [BOX.udta, BOX.meta];
const SHORT_HEADER = 8;
const LONG_HEADER = 16;

type Box = { type: number; body: number; end: number };

function boxAt(bytes: DataView, start: number, limit: number): Box | null {
  const short = bytes.getUint32(start);
  const body = start + (short === 1 ? LONG_HEADER : SHORT_HEADER);
  if (body > limit) return null;
  const size = short === 1 ? bytes.getUint32(start + 8) * 2 ** 32 + bytes.getUint32(start + 12) : short;
  const end = short === 0 ? limit : start + size;
  return body <= end && end <= limit ? { type: bytes.getUint32(start + 4), body, end } : null;
}

function erasePlaces(bytes: DataView<ArrayBuffer>, start: number, limit: number): void {
  for (let at = start; limit - at >= SHORT_HEADER; ) {
    const box = boxAt(bytes, at, limit);
    if (!box) throw new Error("unreadable video");
    if (HOLDERS.includes(box.type)) erasePlaces(bytes, box.body, box.end);
    if (PLACES.includes(box.type)) {
      bytes.setUint32(at + 4, BOX.free);
      new Uint8Array(bytes.buffer, box.body, box.end - box.body).fill(0);
    }
    at = box.end;
  }
}

export async function withoutPlace(video: File): Promise<File> {
  const parts: BlobPart[] = [];
  let copied = 0;
  for (let at = 0; video.size - at >= SHORT_HEADER; ) {
    const header = new DataView(await video.slice(at, at + LONG_HEADER).arrayBuffer());
    const box = boxAt(header, 0, video.size - at);
    const isRead = [...HOLDERS, ...PLACES].includes(header.getUint32(4));
    if (!box && isRead) throw new Error("unreadable video");
    if (!box) break;
    const end = at + box.end;
    if (isRead) {
      const bytes = new DataView(await video.slice(at, end).arrayBuffer());
      erasePlaces(bytes, 0, bytes.byteLength);
      parts.push(video.slice(copied, at), bytes);
      copied = end;
    }
    at = end;
  }
  return copied === 0 ? video : new File([...parts, video.slice(copied)], video.name, { type: video.type });
}
