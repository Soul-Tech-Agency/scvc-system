import { z } from "zod";

import { isCalendarDate } from "@/lib/validators";

import type { PersonRef } from "../api/people";
import type { ObservationSituation } from "../api/observations";
import type { Priority } from "../api/tasks";
import type { ChosenMedia } from "../lib/chosen-media";
import { LONG_TEXT_MAX, LONG_TOO_LONG, TEXT_MAX, TOO_LONG } from "../lib/labels";

export const OBSERVATION_MESSAGES = {
  sector: "Escolha o setor.",
  situation: "Escolha a situação.",
  text: "Descreva o que foi visto.",
  date: "Data inválida. Use dd/mm/aaaa.",
  future: "A data não pode ser no futuro.",
  title: "Informe a ação.",
  responsibles: "Escolha pelo menos um responsável.",
  tooManyResponsibles: "Escolha no máximo 10 responsáveis.",
  priority: "Escolha a prioridade.",
};

export const MAX_RESPONSIBLES = 10;

export const FINDINGS: readonly ObservationSituation[] = ["minor", "moderate", "severe"];

export const SUGGESTED_PRIORITY: Record<ObservationSituation, Priority | ""> = {
  ok: "",
  done: "",
  minor: "low",
  moderate: "medium",
  severe: "high",
};

export type ObservationFormInput = {
  sector_id: string | null;
  point: string;
  situation: ObservationSituation | "";
  text: string;
  date: string;
  openTask: boolean;
  action: { title: string; responsibles: PersonRef[]; deadline: string; priority: Priority | "" };
  files: ChosenMedia[];
};

export function isFinding(situation: ObservationSituation | ""): situation is ObservationSituation {
  return situation !== "" && FINDINGS.includes(situation);
}

export function opensTask(values: Pick<ObservationFormInput, "situation" | "openTask">): boolean {
  return values.situation === "severe" || (isFinding(values.situation) && values.openTask);
}

const length = (text: string) => [...text.trim()].length;

export function observationSchema({
  today,
  sectorRequired,
  withAction = true,
}: {
  today: string;
  sectorRequired: boolean;
  withAction?: boolean;
}) {
  const shape = z.object({
    sector_id: z.string().nullable(),
    point: z.string(),
    situation: z.enum(["ok", "done", "minor", "moderate", "severe", ""]),
    text: z.string(),
    date: z.string(),
    openTask: z.boolean(),
    action: z.object({
      title: z.string(),
      responsibles: z.array(z.object({ kind: z.enum(["member", "employee"]), id: z.string() })),
      deadline: z.string(),
      priority: z.enum(["high", "medium", "low", ""]),
    }),
    files: z.array(z.custom<ChosenMedia>()),
  });
  return shape.superRefine((values, context) => {
    const issue = (path: (string | number)[], message: string) => context.addIssue({ code: "custom", path, message });
    if (sectorRequired && !values.sector_id) issue(["sector_id"], OBSERVATION_MESSAGES.sector);
    if (length(values.point) > TEXT_MAX) issue(["point"], TOO_LONG);
    if (values.situation === "") issue(["situation"], OBSERVATION_MESSAGES.situation);
    if (length(values.text) === 0) issue(["text"], OBSERVATION_MESSAGES.text);
    else if (length(values.text) > LONG_TEXT_MAX) issue(["text"], LONG_TOO_LONG);
    if (!isCalendarDate(values.date)) issue(["date"], OBSERVATION_MESSAGES.date);
    else if (values.date > today) issue(["date"], OBSERVATION_MESSAGES.future);
    if (!withAction || !opensTask(values)) return;
    const { action } = values;
    if (length(action.title) === 0) issue(["action", "title"], OBSERVATION_MESSAGES.title);
    else if (length(action.title) > TEXT_MAX) issue(["action", "title"], TOO_LONG);
    if (action.responsibles.length === 0) issue(["action", "responsibles"], OBSERVATION_MESSAGES.responsibles);
    else if (action.responsibles.length > MAX_RESPONSIBLES)
      issue(["action", "responsibles"], OBSERVATION_MESSAGES.tooManyResponsibles);
    if (action.deadline !== "" && !isCalendarDate(action.deadline)) issue(["action", "deadline"], OBSERVATION_MESSAGES.date);
    if (action.priority === "") issue(["action", "priority"], OBSERVATION_MESSAGES.priority);
  });
}

export function actionBody(action: ObservationFormInput["action"]) {
  return {
    title: action.title.trim(),
    responsibles: action.responsibles,
    deadline: action.deadline === "" ? null : action.deadline,
    priority: action.priority === "" ? null : action.priority,
  };
}
