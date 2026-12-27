import { z } from "zod";

import { isCalendarDate } from "@/lib/validators";

import { refKey, refOf, type PersonRef } from "../api/people";
import type { Priority, RegisterTaskBody, Task, UpdateTaskBody } from "../api/tasks";
import { LONG_TEXT_MAX, LONG_TOO_LONG, TEXT_MAX, TOO_LONG } from "../lib/labels";
import { INVALID_DATE } from "./status-schemas";

export const TASK_MESSAGES = {
  title: "Informe a tarefa.",
  area: "Escolha uma área ativa.",
  responsibles: "Escolha pelo menos um responsável.",
  tooManyResponsibles: "Escolha no máximo 10 responsáveis.",
  priority: "Escolha a prioridade.",
  requester: "Escolha um membro da companhia.",
};

export const MAX_RESPONSIBLES = 10;
export const PRIORITIES = ["high", "medium", "low"] as const;

const personRef = z.object({ kind: z.enum(["member", "employee"]), id: z.string() });

const length = (value: string) => [...value].length;
const longText = z.string().refine((value) => length(value.trim()) <= LONG_TEXT_MAX, LONG_TOO_LONG);

export function taskSchema(formerKeys: readonly string[] = [], { areaRequired = true } = {}) {
  return z.object({
    title: z
      .string()
      .refine((value) => value.trim().length > 0, TASK_MESSAGES.title)
      .refine((value) => length(value.trim()) <= TEXT_MAX, TOO_LONG),
    area_id: z.string().nullable().refine((value) => !areaRequired || (value !== null && value !== ""), TASK_MESSAGES.area),
    sector_id: z.string().nullable(),
    description: longText,
    responsibles: z
      .array(personRef)
      .refine((people) => people.some((person) => !formerKeys.includes(refKey(person))), TASK_MESSAGES.responsibles)
      .refine((people) => people.length <= MAX_RESPONSIBLES, TASK_MESSAGES.tooManyResponsibles),
    deadline: z.string().refine((value) => value === "" || isCalendarDate(value), INVALID_DATE),
    priority: z.enum(PRIORITIES, { error: TASK_MESSAGES.priority }),
    requester_id: z.string().nullable().refine((value) => value !== null && value !== "", TASK_MESSAGES.requester),
    notes: longText,
  });
}

export type TaskInput = z.input<ReturnType<typeof taskSchema>>;
export type TaskValues = z.output<ReturnType<typeof taskSchema>>;

export function emptyTask(requesterId: string | null, areaId: string | null = null): TaskInput {
  return {
    title: "",
    area_id: areaId,
    sector_id: null,
    description: "",
    responsibles: [],
    deadline: "",
    priority: "medium",
    requester_id: requesterId,
    notes: "",
  };
}

export function taskInputOf(task: Task): TaskInput {
  return {
    title: task.title,
    area_id: task.area?.id ?? null,
    sector_id: task.sector?.id ?? null,
    description: task.description ?? "",
    responsibles: task.responsibles.map(refOf),
    deadline: task.deadline ?? "",
    priority: task.priority,
    requester_id: task.requester.user_id,
    notes: task.notes ?? "",
  };
}

const orNull = (value: string | null) => {
  const trimmed = value?.trim() ?? "";
  return trimmed === "" ? null : trimmed;
};

export function registerBodyOf(values: TaskValues): RegisterTaskBody {
  const body: RegisterTaskBody = {
    title: values.title.trim(),
    area_id: values.area_id ?? "",
    responsibles: values.responsibles,
    priority: values.priority as Priority,
  };
  const optional = {
    sector_id: orNull(values.sector_id),
    description: orNull(values.description),
    notes: orNull(values.notes),
    deadline: orNull(values.deadline),
    requester_id: orNull(values.requester_id),
  };
  for (const [key, value] of Object.entries(optional)) {
    if (value !== null) Object.assign(body, { [key]: value });
  }
  return body;
}

export function updateBodyOf(values: TaskValues, task: Task): UpdateTaskBody {
  const before = taskInputOf(task);
  const body: UpdateTaskBody = {};
  if (values.title.trim() !== before.title) body.title = values.title.trim();
  if (values.area_id !== before.area_id) body.area_id = values.area_id;
  if (values.sector_id !== before.sector_id) body.sector_id = values.sector_id;
  if (orNull(values.description) !== orNull(before.description)) body.description = orNull(values.description);
  if (orNull(values.notes) !== orNull(before.notes)) body.notes = orNull(values.notes);
  if (orNull(values.deadline) !== orNull(before.deadline)) body.deadline = orNull(values.deadline);
  if (values.priority !== before.priority) body.priority = values.priority;
  if (values.requester_id !== before.requester_id) body.requester_id = values.requester_id;
  const people: PersonRef[] = values.responsibles;
  const was = before.responsibles;
  if (people.length !== was.length || people.some((person, index) => refKey(person) !== refKey(was[index]))) {
    body.responsibles = people;
  }
  return body;
}
