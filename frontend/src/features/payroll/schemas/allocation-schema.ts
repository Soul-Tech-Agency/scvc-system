import { z } from "zod";

import { percentSchema, type PercentFieldValue } from "@/lib/form-schemas";
import { MAX_RATE_HUNDREDTHS, formatPercent, rateFromHundredths, rateHundredths } from "@/lib/percent";

export const ALLOCATION_MESSAGES = {
  sector: "Escolha o setor.",
  repeated: "Este setor já está nas linhas.",
  missing: (percent: string) => `A soma precisa ser 100%. Faltam ${percent}.`,
  over: (percent: string) => `A soma precisa ser 100%. Passou ${percent}.`,
};

export function sumOf(lines: readonly { percent: PercentFieldValue }[]): number {
  return lines.reduce(
    (total, line) => total + (typeof line.percent === "string" ? (rateHundredths(line.percent) ?? 0) : 0),
    0,
  );
}

export function sumMessage(sum: number): string | null {
  if (sum === MAX_RATE_HUNDREDTHS) return null;
  const difference = formatPercent(rateFromHundredths(Math.abs(MAX_RATE_HUNDREDTHS - sum)));
  return sum < MAX_RATE_HUNDREDTHS ? ALLOCATION_MESSAGES.missing(difference) : ALLOCATION_MESSAGES.over(difference);
}

export const allocationSchema = z.object({
  scope: z.enum(["month", "default"]),
  lines: z
    .array(z.object({ cost_center_id: z.string().min(1, { error: ALLOCATION_MESSAGES.sector }), percent: percentSchema() }))
    .superRefine((lines, context) => {
      lines.forEach((line, index) => {
        if (lines.findIndex((each) => each.cost_center_id === line.cost_center_id) < index) {
          context.addIssue({
            code: "custom",
            message: ALLOCATION_MESSAGES.repeated,
            path: [index, "cost_center_id"],
            input: line.cost_center_id,
          });
        }
      });
    }),
});

export type AllocationInput = z.input<typeof allocationSchema>;
export type AllocationValues = z.output<typeof allocationSchema>;
