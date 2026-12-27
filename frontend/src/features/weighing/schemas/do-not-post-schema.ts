import { z } from "zod";

import { REASON_MAX_LENGTH, REASON_MIN_LENGTH, reasonLength } from "./reason-schema";

export const DO_NOT_POST_MESSAGES = {
  exit: "Escolha a saída já lançada desta carga.",
  difference: "Marque para continuar.",
  tooShort: "Escreva o motivo (pelo menos 3 letras).",
  tooLong: "Use no máximo 500 caracteres.",
};

const reason = z
  .string()
  .trim()
  .refine((text) => reasonLength(text) >= REASON_MIN_LENGTH, DO_NOT_POST_MESSAGES.tooShort)
  .refine((text) => reasonLength(text) <= REASON_MAX_LENGTH, DO_NOT_POST_MESSAGES.tooLong);

export const markDoNotPostSchema = z.object({ exit: z.string().min(1, DO_NOT_POST_MESSAGES.exit), reason });
export const undoDoNotPostSchema = z.object({ reason });

export type MarkDoNotPostValues = z.output<typeof markDoNotPostSchema>;
export type UndoDoNotPostValues = z.output<typeof undoDoNotPostSchema>;
