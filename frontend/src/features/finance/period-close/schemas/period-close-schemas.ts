import { z } from "zod";

import { fileSchema, moneySchema, type FileFieldValue, type NumberFieldValue } from "@/lib/form-schemas";
import { MONTH_MESSAGES, isYearMonth } from "@/lib/month";

import { TEXT_TOO_LONG, isTooLong } from "../../lib/text-limits";
import { DIALOG_TEXTS, FORCED_TEXTS, POST_TEXTS, RECONCILIATION_TEXTS } from "../lib/texts";

export const REASON_MIN = 10;
const REASON_CEILING = 5_000;
export const STATEMENT_ACCEPT = ".ofx";
export const STATEMENT_MAX_BYTES = 2 * 1024 * 1024;

export const STATEMENT_FILE_MESSAGES = {
  type: "Use o arquivo OFX, com final .ofx.",
  tooLarge: "O arquivo passa de 2 MB. Escolha um menor.",
  empty: "O arquivo está vazio.",
};

export const STATEMENT_FILE_REQUIRED = "Escolha o arquivo do extrato.";

export const reasonSchema = z.object({
  reason: z
    .string()
    .transform((value) => value.trim())
    .pipe(
      z
        .string()
        .min(REASON_MIN, { error: DIALOG_TEXTS.reasonShort })
        .refine((reason) => Array.from(reason).length <= REASON_CEILING, DIALOG_TEXTS.reasonLong)
        .regex(/^[^\p{Cc}\p{Cf}\p{Zl}\p{Zp}]*$/u, { error: DIALOG_TEXTS.reasonCharacters }),
    ),
});

export type ReasonInput = z.input<typeof reasonSchema>;
export type ReasonValues = z.output<typeof reasonSchema>;

export const forcedReasonSchema = z.object({
  note: z
    .string()
    .transform((text) => text.replace(/\s+/g, " ").trim())
    .pipe(
      z
        .string()
        .min(1, { error: FORCED_TEXTS.reasonRequired })
        .refine((text) => !isTooLong(text), TEXT_TOO_LONG),
    ),
});

export type ForcedReasonInput = z.input<typeof forcedReasonSchema>;
export type ForcedReasonValues = z.output<typeof forcedReasonSchema>;

export const statementUploadSchema = z.object({
  file: fileSchema({ requiredMessage: STATEMENT_FILE_REQUIRED }),
});

export type StatementUploadInput = { file: FileFieldValue };
export type StatementUploadValues = z.output<typeof statementUploadSchema>;

export const statementBalanceSchema = z.object({
  balance_cents: moneySchema({ positive: false, requiredMessage: RECONCILIATION_TEXTS.typeBalance }),
});

export type StatementBalanceInput = { balance_cents: NumberFieldValue };
export type StatementBalanceValues = z.output<typeof statementBalanceSchema>;

export const postLineSchema = z.object({
  category: z
    .string({ error: POST_TEXTS.categoryRequired })
    .nullable()
    .pipe(z.string({ error: POST_TEXTS.categoryRequired })),
  description: z.string().trim().min(1, { error: POST_TEXTS.descriptionRequired }).refine((text) => !isTooLong(text), TEXT_TOO_LONG),
  planting: z.string().nullable(),
});

export type PostLineInput = z.input<typeof postLineSchema>;
export type PostLineValues = z.output<typeof postLineSchema>;

export const closeSettingsSchema = z.object({
  statement_mode: z.string().pipe(z.enum(["with_statement", "without_statement"], { error: DIALOG_TEXTS.modeRequired })),
  first_close_month: z
    .string()
    .refine((value) => value === "" || isYearMonth(value), { error: MONTH_MESSAGES.invalid })
    .transform((value) => (value === "" ? undefined : value)),
});

export type CloseSettingsInput = z.input<typeof closeSettingsSchema>;
export type CloseSettingsValues = z.output<typeof closeSettingsSchema>;
