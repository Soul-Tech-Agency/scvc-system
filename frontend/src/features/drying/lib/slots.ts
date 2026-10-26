import { tz } from "@date-fns/tz";
import { format } from "date-fns";

import { TIME_ZONE } from "@/lib/formatters";

import type { Reading } from "../api/shifts";

const inSaoPaulo = tz(TIME_ZONE);
const SLOT_MS = 30 * 60_000;
const MINUTE_MS = 60_000;
export const SLOT_COUNT = 25;

export type Slot = { index: number; ms: number; at: string; time: string; date: string; nextDay: boolean };

export type SlotState = "free" | "taken" | "future";

export function slotsOf(startsAt: string): Slot[] {
  const start = Date.parse(startsAt);
  const firstDate = format(new Date(start), "yyyy-MM-dd", { in: inSaoPaulo });
  return Array.from({ length: SLOT_COUNT }, (_, index) => {
    const ms = start + index * SLOT_MS;
    const date = new Date(ms);
    return {
      index,
      ms,
      at: format(date, "yyyy-MM-dd'T'HH:mm:ssXXX", { in: inSaoPaulo }),
      time: format(date, "HH:mm", { in: inSaoPaulo }),
      date: format(date, "dd/MM", { in: inSaoPaulo }),
      nextDay: format(date, "yyyy-MM-dd", { in: inSaoPaulo }) !== firstDate,
    };
  });
}

function sameMinute(a: number, b: number): boolean {
  return Math.floor(a / MINUTE_MS) === Math.floor(b / MINUTE_MS);
}

export function readingAt(slot: Slot, readings: readonly Reading[], exceptId?: string): Reading | undefined {
  return readings.find((reading) => reading.id !== exceptId && sameMinute(Date.parse(reading.read_at), slot.ms));
}

export function slotOfReading(slots: readonly Slot[], reading: Reading): Slot | undefined {
  return slots.find((slot) => sameMinute(Date.parse(reading.read_at), slot.ms));
}

export function nextSlotAfter(slots: readonly Slot[], now: number): Slot | undefined {
  return slots.find((slot) => slot.ms > now);
}

export function isArrived(slot: Slot, now: number): boolean {
  return slot.ms <= now;
}

export function slotState(slot: Slot, readings: readonly Reading[], now: number, exceptId?: string): SlotState {
  if (readingAt(slot, readings, exceptId)) return "taken";
  return slot.ms - SLOT_MS > now ? "future" : "free";
}

export function suggestSlot(
  slots: readonly Slot[],
  readings: readonly Reading[],
  now: number,
  anchor?: Slot,
  exceptId?: string,
): Slot | undefined {
  const free = slots.filter((slot) => slotState(slot, readings, now, exceptId) === "free");
  const last = anchor ?? readings.reduce<Slot | undefined>((latest, reading) => {
    const slot = slotOfReading(slots, reading);
    return slot && (!latest || slot.index > latest.index) ? slot : latest;
  }, undefined);
  if (!last) return free[0];
  return free.find((slot) => slot.index > last.index) ?? free[0];
}

export function slotByTime(slots: readonly Slot[], time: string | null | undefined): Slot | undefined {
  return time ? slots.find((slot) => slot.time === time) : undefined;
}

export function suggestedShift(now: Date): { period: "day" | "night"; date: string; time: string } {
  const hour = Number(format(now, "H", { in: inSaoPaulo }));
  const today = format(now, "yyyy-MM-dd", { in: inSaoPaulo });
  const time = format(now, "HH:mm", { in: inSaoPaulo });
  if (hour >= 7 && hour < 19) return { period: "day", date: today, time };
  if (hour >= 19) return { period: "night", date: today, time };
  const yesterday = format(new Date(now.getTime() - 24 * 60 * 60_000), "yyyy-MM-dd", { in: inSaoPaulo });
  return { period: "night", date: yesterday, time };
}
