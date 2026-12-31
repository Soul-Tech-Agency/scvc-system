import { z } from "zod";

export const REASON_MIN_LENGTH = 3;
export const REASON_MAX_LENGTH = 10_000;

export const REASON_MESSAGES = {
  required: "Informe o motivo da correção.",
  tooShort: "Use pelo menos 3 caracteres.",
  tooLong: "Use no máximo 10.000 caracteres.",
};

export function reasonLength(text: string): number {
  return [...text.trim()].length;
}

export const reasonSchema = z.string().transform((raw, context) => {
  const value = raw.trim();
  const length = reasonLength(value);
  const message =
    length === 0
      ? REASON_MESSAGES.required
      : length < REASON_MIN_LENGTH
        ? REASON_MESSAGES.tooShort
        : length > REASON_MAX_LENGTH
          ? REASON_MESSAGES.tooLong
          : null;
  if (message) {
    context.addIssue({ code: "custom", message, input: raw });
    return z.NEVER;
  }
  return value;
});

export const thirdPartySchema = z.object({ reason: reasonSchema });

export type ThirdPartyInput = z.input<typeof thirdPartySchema>;
export type ThirdPartyValues = z.output<typeof thirdPartySchema>;

export const UNDO_REASON_REQUIRED = "Escreva por que o lançamento está sendo desfeito.";

export const undoReasonSchema = z.object({ reason: z.string().trim().min(1, UNDO_REASON_REQUIRED) });

export type UndoReasonInput = z.input<typeof undoReasonSchema>;
export type UndoReasonValues = z.output<typeof undoReasonSchema>;
