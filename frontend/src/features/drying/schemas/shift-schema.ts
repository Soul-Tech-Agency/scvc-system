import { z } from "zod";

import { isCalendarDate } from "@/lib/validators";

import type { RegisterShiftBody, ShiftPeriod, UpdateShiftBody } from "../api/shifts";
import { TEXT_MAX } from "../lib/labels";

export const SHIFT_MESSAGES = {
  dryer: "Escolha o secador.",
  period: "Escolha o turno.",
  date: "Informe a data do turno.",
  invalidDate: "Data inválida. Use dd/mm/aaaa.",
  future: "A data não pode ser no futuro.",
  operator: "Escolha o operador.",
  tooLong: "Use no máximo 200 caracteres.",
};

const length = (text: string) => [...text.trim()].length;
const optionalText = z.string().refine((text) => length(text) <= TEXT_MAX, SHIFT_MESSAGES.tooLong);

export function singleLine(text: string): string {
  return text.replace(/\s*[\r\n]+\s*/g, " ").trim();
}

export function shiftSchema(today: string) {
  return z.object({
    dryer_id: z.string().nullable().refine((value) => value !== null, SHIFT_MESSAGES.dryer),
    period: z.enum(["day", "night", ""]).refine((value) => value !== "", SHIFT_MESSAGES.period),
    date: z
      .string()
      .min(1, SHIFT_MESSAGES.date)
      .refine(isCalendarDate, SHIFT_MESSAGES.invalidDate)
      .refine((value) => !isCalendarDate(value) || value <= today, SHIFT_MESSAGES.future),
    operator_user_id: z.string().nullable().refine((value) => value !== null, SHIFT_MESSAGES.operator),
    helper_name: optionalText,
    product_id: z.string().nullable(),
    notes: optionalText,
  });
}

export type ShiftInput = z.input<ReturnType<typeof shiftSchema>>;
export type ShiftValues = z.output<ReturnType<typeof shiftSchema>>;
export type ShiftDetailsInput = Pick<ShiftInput, "operator_user_id" | "helper_name" | "product_id" | "notes">;

function optional(text: string): string | undefined {
  const value = singleLine(text);
  return value === "" ? undefined : value;
}

export function registerBodyOf(values: ShiftValues, defaultOperator: string | null): RegisterShiftBody {
  const helper = optional(values.helper_name);
  const notes = optional(values.notes);
  return {
    dryer_id: values.dryer_id ?? "",
    date: values.date,
    period: values.period as ShiftPeriod,
    ...(values.operator_user_id && values.operator_user_id !== defaultOperator
      ? { operator_user_id: values.operator_user_id }
      : {}),
    ...(helper ? { helper_name: helper } : {}),
    ...(values.product_id ? { product_id: values.product_id } : {}),
    ...(notes ? { notes } : {}),
  };
}

export function updateBodyOf(values: ShiftDetailsInput, initial: ShiftDetailsInput): UpdateShiftBody {
  const body: UpdateShiftBody = {};
  if (values.operator_user_id !== initial.operator_user_id) body.operator_user_id = values.operator_user_id;
  if (singleLine(values.helper_name) !== singleLine(initial.helper_name)) body.helper_name = optional(values.helper_name) ?? null;
  if (values.product_id !== initial.product_id) body.product_id = values.product_id;
  if (singleLine(values.notes) !== singleLine(initial.notes)) body.notes = optional(values.notes) ?? null;
  return body;
}
