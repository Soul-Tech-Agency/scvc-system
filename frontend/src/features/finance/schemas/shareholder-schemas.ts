import { z } from "zod";

import { MONEY_MESSAGES, type NumberFieldValue } from "@/lib/form-schemas";

import { priceIssue } from "./board-price-schema";

export const SHAREHOLDER_MESSAGES = {
  partner: "Escolha o sócio.",
  reason: "Informe o motivo para desmarcar.",
};

export const UNMARK_REASON_MAX = 200;

export type ReferencePriceFormInput = { price: NumberFieldValue };
export type ReferencePriceFormValues = { price_per_sack: number };

export const referencePriceSchema = z
  .object({ price: z.custom<NumberFieldValue>() })
  .transform((values, context): ReferencePriceFormValues => {
    const issue = priceIssue(values.price, MONEY_MESSAGES.required, MONEY_MESSAGES.positive);
    if (issue || typeof values.price !== "number") {
      context.addIssue({ code: "custom", message: issue ?? MONEY_MESSAGES.required, path: ["price"], input: values.price });
      return z.NEVER;
    }
    return { price_per_sack: values.price };
  });

export type MarkBillFormInput = { partner: string | null };
export type MarkBillFormValues = { partner_id: string };

export const markBillSchema = z
  .object({ partner: z.string().nullable() })
  .transform((values, context): MarkBillFormValues => {
    if (!values.partner) {
      context.addIssue({ code: "custom", message: SHAREHOLDER_MESSAGES.partner, path: ["partner"], input: values.partner });
      return z.NEVER;
    }
    return { partner_id: values.partner };
  });

export const BY_CPF = "cpf";

export const farmOwnerSchema = z.object({
  partner: z
    .string()
    .min(1, SHAREHOLDER_MESSAGES.partner)
    .transform((partner) => (partner === BY_CPF ? null : partner)),
});

export type FarmOwnerFormInput = z.input<typeof farmOwnerSchema>;
export type FarmOwnerFormValues = z.output<typeof farmOwnerSchema>;

export type UnmarkBillFormInput = { reason: string };

export const unmarkBillSchema = z.object({
  reason: z
    .string()
    .trim()
    .min(1, SHAREHOLDER_MESSAGES.reason)
    .max(UNMARK_REASON_MAX, SHAREHOLDER_MESSAGES.reason),
});

export type UnmarkBillFormValues = z.output<typeof unmarkBillSchema>;
