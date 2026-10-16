import { z } from "zod";

export const CANCEL_REASON_MIN = 15;
export const CANCEL_REASON_MAX = 255;

export const CANCEL_MESSAGES = {
  required: "Informe o motivo do cancelamento.",
  short: "Escreva pelo menos 15 caracteres.",
  long: "O motivo pode ter no máximo 255 caracteres.",
} as const;

export function reasonLength(text: string): number {
  return [...text.trim()].length;
}

export const cancelInvoiceSchema = z.object({
  reason: z.string().transform((raw, context) => {
    const reason = raw.trim();
    const length = reasonLength(reason);
    const message =
      length === 0
        ? CANCEL_MESSAGES.required
        : length < CANCEL_REASON_MIN
          ? CANCEL_MESSAGES.short
          : length > CANCEL_REASON_MAX
            ? CANCEL_MESSAGES.long
            : null;
    if (message) {
      context.addIssue({ code: "custom", message, input: raw });
      return z.NEVER;
    }
    return reason;
  }),
});

export type CancelInvoiceInput = z.input<typeof cancelInvoiceSchema>;
export type CancelInvoiceValues = z.output<typeof cancelInvoiceSchema>;
