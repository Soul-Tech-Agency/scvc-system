import { z } from "zod";

import { isInvalidNumber, moneySchema, type FileFieldValue } from "@/lib/form-schemas";
import { isYearMonth } from "@/lib/month";

import type { RunType } from "../api/types";
import { RUN_TYPES } from "../lib/labels";

export const IMPORT_MAX_BYTES = 5 * 1024 * 1024;
export const IMPORT_ACCEPT = ".csv,.xlsx";
export const LABELLED_RUN_TYPES: readonly RunType[] = ["vacation", "termination"];

export const IMPORT_MESSAGES = {
  month: "Informe o mês.",
  runType: "Escolha o tipo.",
  label: "Informe a identificação da folha.",
  file: "Escolha o arquivo.",
  fileType: "Use um arquivo CSV ou Excel (.csv, .xlsx).",
  fileTooLarge: "O arquivo passa de 5 MB. Escolha um menor.",
  fileEmpty: "O arquivo está vazio.",
  noRows: "O arquivo não tem linhas de dados.",
  unreadable: "Não foi possível ler o arquivo. Confira se ele abre no Excel.",
  totals: "Informe os três totais do contador.",
  reason: "Informe o motivo da correção.",
  reasonLong: "Use no máximo 10.000 caracteres.",
};

export const importFileSchema = z
  .object({
    competence: z.string().refine(isYearMonth, { error: IMPORT_MESSAGES.month }),
    run_type: z
      .string()
      .refine((value) => (RUN_TYPES as readonly string[]).includes(value), { error: IMPORT_MESSAGES.runType })
      .transform((value) => value as RunType),
    label: z.string().trim().max(120),
    file: z.custom<FileFieldValue>().transform((value, context): File => {
      if (value instanceof File) return value;
      context.addIssue({
        code: "custom",
        message: isInvalidNumber(value) ? value.invalid : IMPORT_MESSAGES.file,
        input: value,
      });
      return z.NEVER;
    }),
  })
  .refine((values) => !LABELLED_RUN_TYPES.includes(values.run_type) || values.label.trim() !== "", {
    path: ["label"],
    error: IMPORT_MESSAGES.label,
    when: (payload) => {
      const value = payload.value as { run_type?: unknown; label?: unknown };
      return typeof value.run_type === "string" && typeof value.label === "string";
    },
  });

export type ImportFileInput = z.input<typeof importFileSchema>;
export type ImportFileValues = z.output<typeof importFileSchema>;

export const IMPORT_REASON_MAX = 10_000;

export function reportedTotalsSchema({ correcting }: { correcting: boolean }) {
  return z.object({
    earnings: moneySchema({ positive: false, requiredMessage: IMPORT_MESSAGES.totals }),
    deductions: moneySchema({ positive: false, requiredMessage: IMPORT_MESSAGES.totals }),
    net: moneySchema({ positive: false, requiredMessage: IMPORT_MESSAGES.totals }),
    reason: z
      .string()
      .trim()
      .max(IMPORT_REASON_MAX, { error: IMPORT_MESSAGES.reasonLong })
      .refine((value) => !correcting || value !== "", { error: IMPORT_MESSAGES.reason }),
  });
}

export type ReportedTotalsInput = z.input<ReturnType<typeof reportedTotalsSchema>>;
export type ReportedTotalsValues = z.output<ReturnType<typeof reportedTotalsSchema>>;
