import { z } from "zod";

import { isCalendarDate } from "@/lib/validators";

import { LONG_TEXT_MAX, LONG_TOO_LONG } from "../lib/labels";

export const INVALID_DATE = "Data inválida. Use dd/mm/aaaa.";
export const FUTURE_CONCLUSION = "A data de conclusão não pode ser no futuro.";
export const CANCEL_REASON_REQUIRED = "Informe o motivo do cancelamento.";

export function concludeSchema(today: string) {
  return z.object({
    concluded_on: z
      .string()
      .refine(isCalendarDate, INVALID_DATE)
      .refine((value) => !isCalendarDate(value) || value <= today, FUTURE_CONCLUSION),
  });
}

export type ConcludeInput = z.input<ReturnType<typeof concludeSchema>>;
export type ConcludeValues = z.output<ReturnType<typeof concludeSchema>>;

export const cancelSchema = z.object({
  reason: z
    .string()
    .trim()
    .min(1, CANCEL_REASON_REQUIRED)
    .refine((value) => [...value].length <= LONG_TEXT_MAX, LONG_TOO_LONG),
});

export type CancelInput = z.input<typeof cancelSchema>;
export type CancelValues = z.output<typeof cancelSchema>;
