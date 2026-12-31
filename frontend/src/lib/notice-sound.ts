import { isNoticeSoundOn } from "@/lib/notice-sound-setting";
import { TONE_MS, canPlayNoticeTones, playNoticeTone, type NoticeTone } from "@/lib/notice-tones";

export const OFFLINE_SIGNAL = "offline";
export const OFFLINE_SOUND_EVERY_MS = 60_000;
export const GATHER_MS = 400;
export const TOGETHER_MS = 3_000;
const LATE_MS = 5_000;
const TURN_LIMIT_MS = 3_000;
const CHANNEL = "som-dos-avisos";
export const HEARD_LIMIT = 500;

export type Rise = { key: string; count: number; tone: NoticeTone; lowerAt: number; at: number };
export type Heard = { key: string; count: number; at: number };
type Sound = { tone: NoticeTone | null; at: number; heard: Heard[] };

let pending: Rise[] = [];
let timer: number | null = null;
let heard = new Map<string, Heard>();
let last: Sound | null = null;
let channel: BroadcastChannel | null = null;

export function keepHeard(kept: Map<string, Heard>, entries: Heard[]): void {
  for (const entry of entries) {
    kept.delete(entry.key);
    kept.set(entry.key, entry);
  }
  for (const key of kept.keys()) {
    if (kept.size <= HEARD_LIMIT) return;
    kept.delete(key);
  }
}

function remember(sound: Sound): void {
  if (sound.tone !== null) last = sound;
  keepHeard(heard, sound.heard);
}

export function joinNoticeSounds(): () => void {
  if (channel !== null || typeof BroadcastChannel === "undefined") return () => undefined;
  const joined = new BroadcastChannel(CHANNEL);
  joined.onmessage = (event: MessageEvent<Sound>) => remember(event.data);
  channel = joined;
  return () => {
    joined.close();
    if (channel === joined) channel = null;
  };
}

export function isUnknown(rise: Rise, known: Heard | undefined): boolean {
  return !known || known.at < rise.lowerAt || known.count < rise.count;
}

function isNew(rise: Rise, now: number): boolean {
  if (now - rise.at > LATE_MS) return false;
  const known = heard.get(rise.key);
  if (known && rise.key === OFFLINE_SIGNAL && now - known.at < OFFLINE_SOUND_EVERY_MS) return false;
  return isUnknown(rise, known);
}

function isTogether(tone: NoticeTone, now: number): boolean {
  if (last === null || now - last.at > TOGETHER_MS) return false;
  return tone === "notice" || last.tone === "urgent";
}

export function holdTurn(): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, TONE_MS));
}

function untilFrozen(work: Promise<void>): Promise<void> {
  return new Promise((resolve, reject) => {
    const free = () => resolve();
    document.addEventListener("freeze", free, { once: true });
    void work.then(resolve, reject).finally(() => document.removeEventListener("freeze", free));
  });
}

async function soundOnce(rises: Rise[]): Promise<void> {
  const now = Date.now();
  const fresh = rises.filter((rise) => isNew(rise, now));
  if (fresh.length === 0 || !isNoticeSoundOn()) return;
  const tone = fresh.some((rise) => rise.tone === "urgent") ? "urgent" : "notice";
  const joinsLast = isTogether(tone, now);
  if (!joinsLast && !(await playNoticeTone(tone))) return;
  const sound: Sound = {
    tone: joinsLast ? null : tone,
    at: now,
    heard: fresh.map(({ key, count }) => ({ key, count, at: now })),
  };
  remember(sound);
  channel?.postMessage(sound);
  if (navigator.locks) await holdTurn();
}

function isTimeout(error: unknown): boolean {
  return typeof error === "object" && error !== null && "name" in error && error.name === "TimeoutError";
}

export async function inTurn(name: string, work: () => Promise<void>): Promise<void> {
  if (!navigator.locks) return work();
  try {
    await navigator.locks.request(name, { signal: AbortSignal.timeout(TURN_LIMIT_MS) }, () => untilFrozen(work()));
  } catch (error) {
    if (isTimeout(error)) await work();
  }
}

function flush(): void {
  if (timer !== null) window.clearTimeout(timer);
  timer = null;
  const rises = pending;
  pending = [];
  if (!isNoticeSoundOn() || !canPlayNoticeTones()) return;
  inTurn(CHANNEL, () => soundOnce(rises)).catch(() => undefined);
}

export function soundFor(rises: Rise[]): void {
  pending.push(...rises);
  if (document.visibilityState === "hidden" || rises.some((rise) => rise.tone === "urgent")) flush();
  else timer ??= window.setTimeout(flush, GATHER_MS);
}

export function forgetNoticeSounds(): void {
  if (timer !== null) window.clearTimeout(timer);
  timer = null;
  pending = [];
  heard = new Map();
  last = null;
}
