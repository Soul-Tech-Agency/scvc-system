import { z } from "zod";

const REQUIRED = "Escolha o lançamento.";

export type LinkAdvanceInput = { entry: string | null };

export const linkAdvanceSchema = z.object({
  entry: z
    .string({ error: REQUIRED })
    .nullable()
    .pipe(z.string({ error: REQUIRED })),
});

export type LinkAdvanceValues = z.output<typeof linkAdvanceSchema>;
