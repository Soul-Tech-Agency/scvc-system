import { z } from "zod";

import { moneySchema } from "@/lib/form-schemas";

import type { GuideComponent, GuideKind } from "../api/types";
import { GUIDE_COMPONENTS, GUIDE_KINDS } from "../lib/labels";

export const GUIDE_MESSAGES = {
  kind: "Escolha a guia.",
  titles: "Marque ao menos uma conta a pagar.",
  code: "Escolha o código.",
  codeRepeated: "Este código já está na guia.",
  amount: "Informe o valor.",
  newCode: "Informe o código.",
  description: "Informe a descrição.",
  component: "Escolha o que o código paga.",
};

export const REVENUE_CODE_MAX = 12;
export const REVENUE_CODE_DESCRIPTION_MAX = 120;

function oneOf<T extends string>(values: readonly T[], error: string) {
  return z
    .string()
    .refine((value) => (values as readonly string[]).includes(value), { error })
    .transform((value) => value as T);
}

export const guideSchema = z.object({
  kind: oneOf<GuideKind>(GUIDE_KINDS, GUIDE_MESSAGES.kind),
  thirteenth: z.boolean(),
  titles: z.array(z.string()).min(1, { error: GUIDE_MESSAGES.titles }),
  lines: z
    .array(
      z.object({
        code: z.string().min(1, { error: GUIDE_MESSAGES.code }),
        amount: moneySchema({ requiredMessage: GUIDE_MESSAGES.amount }),
      }),
    )
    .superRefine((lines, context) => {
      lines.forEach((line, index) => {
        if (line.code !== "" && lines.findIndex((other) => other.code === line.code) !== index) {
          context.addIssue({ code: "custom", message: GUIDE_MESSAGES.codeRepeated, path: [index, "code"] });
        }
      });
    }),
});

export type GuideInput = z.input<typeof guideSchema>;
export type GuideValues = z.output<typeof guideSchema>;

export const revenueCodeSchema = z.object({
  code: z.string().trim().min(1, { error: GUIDE_MESSAGES.newCode }).max(REVENUE_CODE_MAX),
  description: z.string().trim().min(1, { error: GUIDE_MESSAGES.description }).max(REVENUE_CODE_DESCRIPTION_MAX),
  component: oneOf<GuideComponent>(GUIDE_COMPONENTS, GUIDE_MESSAGES.component),
});

export type RevenueCodeInput = z.input<typeof revenueCodeSchema>;
export type RevenueCodeValues = z.output<typeof revenueCodeSchema>;
