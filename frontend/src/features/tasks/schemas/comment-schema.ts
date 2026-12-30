import { z } from "zod";

import { COMMENT_MAX, COMMENT_TOO_LONG } from "../lib/labels";

export const COMMENT_REQUIRED = "Escreva o comentário.";

export const commentSchema = z.object({
  text: z
    .string()
    .transform((raw) => raw.trim())
    .pipe(
      z
        .string()
        .min(1, COMMENT_REQUIRED)
        .refine((value) => [...value].length <= COMMENT_MAX, COMMENT_TOO_LONG),
    ),
});

export type CommentInput = z.input<typeof commentSchema>;
export type CommentValues = z.output<typeof commentSchema>;
