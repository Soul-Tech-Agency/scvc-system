import { z } from "zod";

import type { ManagementCategory, RubricNature } from "../api/types";
import { MANAGEMENT_CATEGORIES, RUBRIC_NATURES } from "../lib/labels";

export const RUBRIC_MESSAGES = {
  code: "Informe o código.",
  codeFormat: "Use até 12 letras, números, ponto ou hífen, sem espaços.",
  description: "Informe a descrição.",
  nature: "Escolha a natureza.",
  category: "Escolha a categoria.",
};

export const RUBRIC_CODE_MAX = 12;
export const RUBRIC_DESCRIPTION_MAX = 80;

export const rubricSchema = z.object({
  code: z
    .string()
    .trim()
    .min(1, { error: RUBRIC_MESSAGES.code })
    .regex(/^[0-9A-Za-z.-]{1,12}$/, { error: RUBRIC_MESSAGES.codeFormat }),
  description: z.string().trim().min(1, { error: RUBRIC_MESSAGES.description }).max(RUBRIC_DESCRIPTION_MAX),
  nature: z
    .string()
    .nullable()
    .refine((value) => value !== null && (RUBRIC_NATURES as readonly string[]).includes(value), {
      error: RUBRIC_MESSAGES.nature,
    })
    .transform((value) => value as RubricNature),
  in_inss_base: z.boolean(),
  in_fgts_base: z.boolean(),
  in_irrf_base: z.boolean(),
  management_category: z
    .string()
    .refine((value) => (MANAGEMENT_CATEGORIES as readonly string[]).includes(value), {
      error: RUBRIC_MESSAGES.category,
    })
    .transform((value) => value as ManagementCategory),
});

export type RubricInput = z.input<typeof rubricSchema>;
export type RubricValues = z.output<typeof rubricSchema>;
