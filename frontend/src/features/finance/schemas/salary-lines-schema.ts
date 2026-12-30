import { z } from "zod";

import { moneySchema, nameSchema } from "@/lib/form-schemas";

import { SALARY_LINE_KINDS } from "../lib/salary-lines";

export const MAX_SALARY_LINES = 30;
export const SALARY_LINE_TEXT_MAX = 200;

export const salaryLinesSchema = z.object({
  lines: z.array(
    z.object({
      name: nameSchema({ requiredMessage: "Informe o nome da linha." }),
      kind: z.enum(SALARY_LINE_KINDS),
      amount: moneySchema(),
      notes: z
        .string()
        .trim()
        .transform((value) => (value === "" ? null : value)),
    }),
  ),
});

export type SalaryLinesInput = z.input<typeof salaryLinesSchema>;
export type SalaryLinesValues = z.output<typeof salaryLinesSchema>;
