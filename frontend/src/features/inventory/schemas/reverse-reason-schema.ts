import { z } from "zod";

import { TEXT_MAX_LENGTH, TEXT_TOO_LONG } from "../lib/text-limits";

export function singleLine(text: string): string {
  return text.replace(/\r\n|[\r\n\t]/g, " ");
}

export const reverseReasonSchema = z.object({
  reason: z
    .string()
    .transform((reason) => reason.trim())
    .refine((reason) => Array.from(reason).length <= TEXT_MAX_LENGTH, TEXT_TOO_LONG)
    .transform((reason) => (reason === "" ? null : reason)),
});

export type ReverseReasonInput = z.input<typeof reverseReasonSchema>;
export type ReverseReasonValues = z.output<typeof reverseReasonSchema>;
