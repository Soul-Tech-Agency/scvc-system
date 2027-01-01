import { z } from "zod";

import {
  moneySchema,
  monthSchema,
  nameSchema,
  optionalMonthSchema,
  percentSchema,
  type NumberFieldValue,
  type PercentFieldValue,
} from "@/lib/form-schemas";

import type { SetRepeatingSalaryLinesBody } from "../api/employee-payments";
import { SALARY_LINE_KINDS } from "../lib/salary-lines";
import { TEXT_TOO_LONG, isTooLong } from "../lib/text-limits";

export const VALUE_KINDS = ["amount", "rate"] as const;
export const VALUE_KIND_LABELS: Record<(typeof VALUE_KINDS)[number], string> = {
  amount: "Valor fixo",
  rate: "% do bruto",
};

const common = {
  name: nameSchema({ requiredMessage: "Informe o nome da linha." }),
  kind: z.enum(SALARY_LINE_KINDS),
  lastMonth: optionalMonthSchema(),
  notes: z
    .string()
    .trim()
    .refine((text) => !isTooLong(text), TEXT_TOO_LONG)
    .transform((value) => (value === "" ? null : value)),
};

export const repeatingLinesSchema = z
  .object({
    firstMonth: monthSchema(),
    lines: z.array(
      z.discriminatedUnion("valueKind", [
        z.object({
          ...common,
          valueKind: z.literal("amount"),
          amount: moneySchema(),
          rate: z.custom<PercentFieldValue>(() => true),
        }),
        z.object({
          ...common,
          valueKind: z.literal("rate"),
          amount: z.custom<NumberFieldValue>(() => true),
          rate: percentSchema(),
        }),
      ]),
    ),
  })
  .transform(
    ({ firstMonth, lines }): Omit<SetRepeatingSalaryLinesBody, "version"> => ({
      first_month: firstMonth,
      lines: lines.map((line) => ({
        name: line.name,
        kind: line.kind,
        amount: line.valueKind === "amount" ? line.amount : null,
        rate: line.valueKind === "rate" ? line.rate : null,
        notes: line.notes,
        last_month: line.lastMonth,
      })),
    }),
  );

export type RepeatingLinesInput = z.input<typeof repeatingLinesSchema>;
export type RepeatingLinesValues = z.output<typeof repeatingLinesSchema>;
