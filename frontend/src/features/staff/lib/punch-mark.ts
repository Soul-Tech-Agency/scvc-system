import { minutesBetween } from "@/lib/api/server-time";

export type PunchMark = {
  sentAt: number;
  lastPunchId?: string | null;
  saved: { id: string; punchedAt: string } | null;
};

export type PunchOwner = { userId: string; companyId: string };

const UNCONFIRMED_FOR = 12 * 60 * 60 * 1000;

const withoutStorage = new Map<string, PunchMark>();

const keyOf = ({ userId, companyId }: PunchOwner) => `time-clock-punch:${userId}:${companyId}`;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isPunchMark(value: unknown): value is PunchMark {
  if (!isRecord(value) || typeof value.sentAt !== "number" || !Number.isFinite(value.sentAt)) return false;
  if (value.lastPunchId !== undefined && value.lastPunchId !== null && typeof value.lastPunchId !== "string") return false;
  if (value.saved === null) return true;
  return (
    isRecord(value.saved) &&
    typeof value.saved.id === "string" &&
    typeof value.saved.punchedAt === "string" &&
    !Number.isNaN(Date.parse(value.saved.punchedAt))
  );
}

function stored(key: string): unknown {
  try {
    return JSON.parse(window.sessionStorage.getItem(key) ?? "null");
  } catch {
    return null;
  }
}

export function clearPunchMark(owner: PunchOwner): void {
  const key = keyOf(owner);
  withoutStorage.delete(key);
  try {
    window.sessionStorage.removeItem(key);
  } catch {
    return;
  }
}

export function keepPunchMark(owner: PunchOwner, mark: PunchMark): void {
  const key = keyOf(owner);
  clearPunchMark(owner);
  try {
    window.sessionStorage.setItem(key, JSON.stringify(mark));
  } catch {
    withoutStorage.set(key, mark);
  }
}

export function readPunchMark(owner: PunchOwner): PunchMark | null {
  const key = keyOf(owner);
  const mark = withoutStorage.get(key) ?? stored(key);
  if (!isPunchMark(mark)) return null;
  return mark.saved || Date.now() - mark.sentAt <= UNCONFIRMED_FOR ? mark : null;
}

export function minutesSince(mark: PunchMark, now: number): number {
  return minutesBetween(new Date(mark.sentAt).toISOString(), new Date(now).toISOString());
}
