import { TZDate, tz } from "@date-fns/tz";
import { format, parseISO } from "date-fns";

import { TIME_ZONE } from "@/lib/formatters";

const MOMENT_FORMAT = "yyyy-MM-dd'T'HH:mm:ssxxx";
const TIME = /^([01]\d|2[0-3]):([0-5]\d)$/;
const inBrasilia = tz(TIME_ZONE);

export function isTime(value: string): boolean {
  return TIME.test(value);
}

export function brasiliaMoment(date: string, time: string): string {
  const [year, month, day] = date.split("-").map(Number);
  const [hours, minutes] = time.split(":").map(Number);
  return format(new TZDate(year, month - 1, day, hours, minutes, 0, 0, TIME_ZONE), MOMENT_FORMAT);
}

export function brasiliaParts(instant: Date | string): { date: string; time: string } {
  const value = typeof instant === "string" ? parseISO(instant) : instant;
  return {
    date: format(value, "yyyy-MM-dd", { in: inBrasilia }),
    time: format(value, "HH:mm", { in: inBrasilia }),
  };
}

export function instantMoment(instant: number): string {
  return format(new Date(instant), "yyyy-MM-dd'T'HH:mm:ss.SSSxxx", { in: inBrasilia });
}

export function momentOf(date: string, time: string): number {
  return new Date(brasiliaMoment(date, time)).getTime();
}

export function startOfMinute(now: number): number {
  return Math.floor(now / 60_000) * 60_000;
}
