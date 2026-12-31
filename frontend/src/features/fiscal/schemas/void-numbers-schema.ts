import { z } from "zod";

import { refusedCharacter, sentLength } from "../lib/sefaz-text";
import { parseWholeNumber } from "./fiscal-profile-schema";

export const VOID_REASON_MIN = 15;
export const VOID_REASON_MAX = 255;

export const VOID_MESSAGES = {
  number: "Informe um número de 1 a 999.999.999.",
  order: "O último número não pode ser menor que o primeiro.",
  reason: "O motivo deve ter de 15 a 255 caracteres.",
  control: "O motivo tem caracteres inválidos.",
} as const;

const MAX_NUMBER = 999_999_999;

const noteNumber = z.string().transform((raw, context): number => {
  const value = parseWholeNumber(raw, MAX_NUMBER);
  if (value) return value;
  context.addIssue({ code: "custom", message: VOID_MESSAGES.number, input: raw });
  return z.NEVER;
});

function reasonProblem(reason: string): string | null {
  const length = sentLength(reason);
  if (/\p{Cc}/u.test(reason)) return VOID_MESSAGES.control;
  if (length < VOID_REASON_MIN || length > VOID_REASON_MAX) return VOID_MESSAGES.reason;
  const refused = refusedCharacter(reason);
  return refused === null ? null : `O motivo tem um caractere que a SEFAZ não aceita: ${refused}. Troque ou apague.`;
}

export const voidNumbersSchema = z
  .object({
    first_number: noteNumber,
    last_number: noteNumber,
    reason: z
      .string()
      .trim()
      .superRefine((reason, context) => {
        const message = reasonProblem(reason);
        if (message !== null) context.addIssue({ code: "custom", message });
      }),
  })
  .refine(({ first_number, last_number }) => first_number <= last_number, {
    path: ["last_number"],
    message: VOID_MESSAGES.order,
  });

export type VoidNumbersInput = z.input<typeof voidNumbersSchema>;
export type VoidNumbersValues = z.output<typeof voidNumbersSchema>;
