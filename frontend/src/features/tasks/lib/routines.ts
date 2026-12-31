import { differenceInCalendarDays, getISODay, parseISO } from "date-fns";

import type { components } from "@/lib/api/schema";
import { formatCalendarDate } from "@/lib/formatters";
import { addDays } from "@/lib/period";
import { isCalendarDate } from "@/lib/validators";

import { frequencyText } from "./labels";

export type Recurrence = components["schemas"]["RecurrenceBody"];

export const MIN_EVERY_DAYS = 2;
export const MAX_EVERY_DAYS = 365;

export const WEEKDAYS = [
  { value: 7, short: "Dom", name: "Domingo" },
  { value: 1, short: "Seg", name: "Segunda-feira" },
  { value: 2, short: "Ter", name: "Terça-feira" },
  { value: 3, short: "Qua", name: "Quarta-feira" },
  { value: 4, short: "Qui", name: "Quinta-feira" },
  { value: 5, short: "Sex", name: "Sexta-feira" },
  { value: 6, short: "Sáb", name: "Sábado" },
] as const;

export function longDay(day: string): string {
  const weekday = WEEKDAYS.find(({ value }) => value === getISODay(parseISO(day)));
  return `${weekday?.name}, ${formatCalendarDate(day)}`;
}

export function recurrenceText({ kind, every_days, weekdays }: Recurrence): string {
  if (kind === "daily") return frequencyText(1);
  if (kind === "every_n_days") return frequencyText(every_days ?? 1);
  const names = (weekdays ?? []).map((value) => WEEKDAYS.find((day) => day.value === value)?.short.toLowerCase());
  return `Semanal: ${names.join(", ")}`;
}

export function nextDueDays({ kind, every_days, weekdays }: Recurrence, startDate: string, today: string, count = 3): string[] {
  const every = every_days ?? 0;
  const chosen = weekdays ?? [];
  if (kind === "every_n_days" && every < MIN_EVERY_DAYS) return [];
  if (kind === "weekly" && chosen.length === 0) return [];
  const isDue = (day: string) =>
    kind === "daily" ||
    (kind === "weekly"
      ? chosen.includes(getISODay(parseISO(day)))
      : differenceInCalendarDays(parseISO(day), parseISO(startDate)) % every === 0);
  const days: string[] = [];
  for (let day = startDate > today ? startDate : today; days.length < count && isCalendarDate(day); day = addDays(day, 1)) {
    if (isDue(day)) days.push(day);
  }
  return days;
}
