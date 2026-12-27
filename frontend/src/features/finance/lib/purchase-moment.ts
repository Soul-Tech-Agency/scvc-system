import { isCalendarDate } from "@/lib/validators";

import { brasiliaParts, isTime, momentOf } from "./moment";

export type BoardPriceMoment = number | "latest" | null;

export type PurchaseMoment = { date: string; time: string; at: BoardPriceMoment };

export function purchaseMomentOf(typed: { date: string | null; time: string | null }, now: number): PurchaseMoment {
  const current = brasiliaParts(new Date(now));
  const date = typed.date ?? current.date;
  if (typed.time !== null) {
    const complete = isCalendarDate(date) && isTime(typed.time);
    return { date, time: typed.time, at: complete ? momentOf(date, typed.time) : null };
  }
  if (date === current.date) return { ...current, at: "latest" };
  return { date, time: isCalendarDate(date) ? "" : current.time, at: null };
}
