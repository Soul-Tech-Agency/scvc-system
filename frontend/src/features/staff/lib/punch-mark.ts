import { minutesBetween } from "@/lib/api/server-time";

export type PunchMark = { sentAt: number; saved: { id: string; punchedAt: string } | null };

export type PunchOwner = { userId: string; companyId: string };

const keyOf = ({ userId, companyId }: PunchOwner) => `time-clock-punch:${userId}:${companyId}`;

export function keepPunchMark(owner: PunchOwner, mark: PunchMark): void {
  try {
    window.sessionStorage.setItem(keyOf(owner), JSON.stringify(mark));
  } catch {
    return;
  }
}

export function clearPunchMark(owner: PunchOwner): void {
  try {
    window.sessionStorage.removeItem(keyOf(owner));
  } catch {
    return;
  }
}

export function readPunchMark(owner: PunchOwner): PunchMark | null {
  try {
    const stored = window.sessionStorage.getItem(keyOf(owner));
    return stored ? (JSON.parse(stored) as PunchMark) : null;
  } catch {
    return null;
  }
}

export function minutesSince(mark: PunchMark, now: number): number {
  return minutesBetween(new Date(mark.sentAt).toISOString(), new Date(now).toISOString());
}
