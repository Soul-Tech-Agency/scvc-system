import { z } from "zod";

export const TITLE_FROM_NOTE_MESSAGES = { category: "Escolha a categoria." } as const;

export const titleFromNoteSchema = z.object({
  category_id: z.string().min(1, TITLE_FROM_NOTE_MESSAGES.category),
  description: z.string().transform((value) => value.trim()),
});

export type TitleFromNoteInput = z.input<typeof titleFromNoteSchema>;
export type TitleFromNoteValues = z.output<typeof titleFromNoteSchema>;
