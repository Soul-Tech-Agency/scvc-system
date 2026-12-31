import { z } from "zod";

import { isCalendarDate } from "@/lib/validators";

import { refKey, refOf, type PersonRef } from "../api/people";
import type { RegisterRoutineBody, Routine, UpdateRoutineBody } from "../api/routines";
import { TEXT_MAX, TOO_LONG } from "../lib/labels";
import { MAX_EVERY_DAYS, MIN_EVERY_DAYS, type Recurrence } from "../lib/routines";
import { INVALID_DATE } from "./status-schemas";
import { taskSchema } from "./task-schema";

export const ROUTINE_MESSAGES = {
  title: "Informe a rotina.",
  kind: "Escolha como a rotina se repete.",
  everyDays: "Informe a cada quantos dias, de 2 a 365.",
  weekdays: "Escolha pelo menos um dia da semana.",
  item: "Informe o item.",
  tooManyItems: "A lista pode ter no máximo 30 itens.",
};

export const MAX_ITEMS = 30;
export const RECURRENCE_KINDS = ["daily", "every_n_days", "weekly"] as const;

type ItemInput = { item_id: string | null; text: string };

const line = z.string().refine((value) => [...value.trim()].length <= TEXT_MAX, TOO_LONG);
const isBlank = (text: string) => text.trim() === "";

function withoutLastNewBlank(items: ItemInput[]): ItemInput[] {
  const last = items.at(-1);
  const isNewBlank = last?.item_id === null && isBlank(last.text);
  return isNewBlank && items.some(({ text }) => !isBlank(text)) ? items.slice(0, -1) : items;
}

function everyDaysOf(text: string): number | null {
  const days = /^\d+$/.test(text) ? Number(text) : 0;
  return days >= MIN_EVERY_DAYS && days <= MAX_EVERY_DAYS ? days : null;
}

export function routineSchema(formerKeys: readonly string[] = []) {
  const { area_id, sector_id, responsibles } = taskSchema(formerKeys).shape;
  return z
    .object({
      title: line.refine((value) => !isBlank(value), ROUTINE_MESSAGES.title),
      area_id,
      sector_id,
      responsibles,
      kind: z.enum(RECURRENCE_KINDS, { error: ROUTINE_MESSAGES.kind }),
      every_days: z.string(),
      weekdays: z.array(z.number()),
      start_date: z.string().refine(isCalendarDate, INVALID_DATE),
      items: z
        .array(z.object({ item_id: z.string().nullable(), text: line }))
        .max(MAX_ITEMS, ROUTINE_MESSAGES.tooManyItems)
        .superRefine((items, context) => {
          withoutLastNewBlank(items).forEach(({ text }, index) => {
            if (isBlank(text)) context.addIssue({ code: "custom", path: [index, "text"], message: ROUTINE_MESSAGES.item });
          });
        })
        .transform(withoutLastNewBlank),
    })
    .superRefine((values, context) => {
      if (values.kind === "every_n_days" && everyDaysOf(values.every_days) === null) {
        context.addIssue({ code: "custom", path: ["every_days"], message: ROUTINE_MESSAGES.everyDays });
      }
      if (values.kind === "weekly" && values.weekdays.length === 0) {
        context.addIssue({ code: "custom", path: ["weekdays"], message: ROUTINE_MESSAGES.weekdays });
      }
    });
}

export type RoutineInput = z.input<ReturnType<typeof routineSchema>>;
export type RoutineValues = z.output<ReturnType<typeof routineSchema>>;

export function emptyRoutine(
  today: string,
  { area_id = null, responsibles = [] }: { area_id?: string | null; responsibles?: PersonRef[] } = {},
): RoutineInput {
  return {
    title: "",
    area_id,
    sector_id: null,
    responsibles,
    kind: "daily",
    every_days: String(MIN_EVERY_DAYS),
    weekdays: [],
    start_date: today,
    items: [],
  };
}

export function routineInputOf(routine: Routine): RoutineInput {
  return {
    title: routine.title,
    area_id: routine.area.id,
    sector_id: routine.sector?.id ?? null,
    responsibles: routine.responsibles.map(refOf),
    kind: routine.recurrence.kind,
    every_days: String(routine.recurrence.every_days ?? MIN_EVERY_DAYS),
    weekdays: routine.recurrence.weekdays,
    start_date: routine.start_date,
    items: routine.items.map(({ id, text }) => ({ item_id: id, text })),
  };
}

export function recurrenceOf({ kind, every_days, weekdays }: Pick<RoutineInput, "kind" | "every_days" | "weekdays">): Recurrence {
  if (kind === "every_n_days") return { kind, every_days: everyDaysOf(every_days) };
  if (kind === "weekly") return { kind, weekdays: [...weekdays].sort((a, b) => a - b) };
  return { kind };
}

function itemsBodyOf(items: RoutineInput["items"]) {
  return items.map(({ item_id, text }) => ({ ...(item_id ? { id: item_id } : {}), text: text.trim() }));
}

export function registerRoutineBodyOf(values: RoutineValues): RegisterRoutineBody {
  return {
    title: values.title.trim(),
    area_id: values.area_id ?? "",
    ...(values.sector_id ? { sector_id: values.sector_id } : {}),
    responsibles: values.responsibles,
    recurrence: recurrenceOf(values),
    start_date: values.start_date,
    items: itemsBodyOf(values.items),
  };
}

export function updateRoutineBodyOf(values: RoutineValues, routine: Routine): UpdateRoutineBody {
  const before = routineInputOf(routine);
  const changed = (now: unknown, was: unknown) => JSON.stringify(now) !== JSON.stringify(was);
  const title = values.title.trim();
  const recurrence = recurrenceOf(values);
  const items = itemsBodyOf(values.items);
  return {
    ...(title !== before.title ? { title } : {}),
    ...(values.area_id !== before.area_id ? { area_id: values.area_id } : {}),
    ...(values.sector_id !== before.sector_id ? { sector_id: values.sector_id } : {}),
    ...(changed(values.responsibles.map(refKey), before.responsibles.map(refKey)) ? { responsibles: values.responsibles } : {}),
    ...(changed(recurrence, recurrenceOf(before)) ? { recurrence } : {}),
    ...(values.start_date !== before.start_date ? { start_date: values.start_date } : {}),
    ...(changed(items, itemsBodyOf(before.items)) ? { items } : {}),
  };
}
