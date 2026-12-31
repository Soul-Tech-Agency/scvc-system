import { z } from "zod";

import { refusedCharacter, sentLength } from "../lib/sefaz-text";

export const CORRECTION_MIN = 15;
export const CORRECTION_MAX = 1_000;

export const CORRECTION_MESSAGE = "A correção precisa ter de 15 a 1.000 caracteres, em uma só linha.";

export const correctInvoiceSchema = z.object({
  text: z
    .string()
    .trim()
    .refine((text) => {
      const length = sentLength(text);
      return length >= CORRECTION_MIN && length <= CORRECTION_MAX && !/\p{Cc}/u.test(text);
    }, CORRECTION_MESSAGE)
    .superRefine((text, context) => {
      const refused = /\p{Cc}/u.test(text) ? null : refusedCharacter(text);
      if (refused !== null) {
        context.addIssue({
          code: "custom",
          message: `A correção tem um caractere que a SEFAZ não aceita: ${refused}. Troque ou apague.`,
        });
      }
    }),
});

export type CorrectInvoiceInput = z.input<typeof correctInvoiceSchema>;
export type CorrectInvoiceValues = z.output<typeof correctInvoiceSchema>;
