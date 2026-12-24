import { minutesBetween } from "@/lib/api/server-time";

export type PunchMark = { sentAt: number; saved: { id: string; punchedAt: string } | null };

const keyOf = (companyId: string) => `time-clock-punch:${companyId}`;

export function keepPunchMark(companyId: string, mark: PunchMark): void {
  try {
    window.sessionStorage.setItem(keyOf(companyId), JSON.stringify(mark));
  } catch {
    return;
  }
}

export function clearPunchMark(companyId: string): void {
  try {
    window.sessionStorage.removeItem(keyOf(companyId));
  } catch {
    return;
  }
}

export function readPunchMark(companyId: string): PunchMark | null {
  try {
    const stored = window.sessionStorage.getItem(keyOf(companyId));
    return stored ? (JSON.parse(stored) as PunchMark) : null;
  } catch {
    return null;
  }
}

export function minutesSince(mark: PunchMark, now: number): number {
  return minutesBetween(new Date(mark.sentAt).toISOString(), new Date(now).toISOString());
}
