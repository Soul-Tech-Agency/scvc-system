import { z } from "zod";

export const REVERSE_REASON_MAX = 200;
export const REVERSE_REASON_TOO_LONG = "Use no máximo 200 caracteres.";

export function reverseReasonLength(reason: string): number {
  return Array.from(reason.trim()).length;
}

export function singleLine(text: string): string {
  return text.replace(/\r\n|[\r\n\t]/g, " ");
}

export const reverseReasonSchema = z.object({
  reason: z
    .string()
    .transform((reason) => reason.trim())
    .refine((reason) => Array.from(reason).length <= REVERSE_REASON_MAX, REVERSE_REASON_TOO_LONG)
    .transform((reason) => (reason === "" ? null : reason)),
});

export type ReverseReasonInput = z.input<typeof reverseReasonSchema>;
export type ReverseReasonValues = z.output<typeof reverseReasonSchema>;
