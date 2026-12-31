import { z } from "zod";

import { moneySchema, type NumberFieldValue } from "@/lib/form-schemas";

import { CARD_ENTRY_TEXTS } from "../lib/card-entry-texts";
import { paymentDateSchema } from "./payment-date";
import { cardInstallmentsOf } from "./settlement-schema";

export const CARD_ENTRY_MESSAGES = {
  kind: "Escolha o que é o encargo.",
  description: "Informe a descrição.",
  descriptionLength: "Use até 200 caracteres.",
  amount: "Informe o valor.",
  chargeDate: "Informe a data do encargo.",
  refundDate: "Informe a data do reembolso.",
  category: "Escolha a categoria da despesa.",
  parts: "Informe de 1 a 99 partes.",
};

const MAX_DESCRIPTION = 200;
const categorySchema = z
  .string({ error: CARD_ENTRY_MESSAGES.category })
  .nullable()
  .pipe(z.string({ error: CARD_ENTRY_MESSAGES.category }));

export type ChargeInput = {
  kind: string;
  description: string;
  amount: NumberFieldValue;
  date: string;
  category: string | null;
};

export const chargeSchema = z
  .object({
    kind: z.string().min(1, { error: CARD_ENTRY_MESSAGES.kind }),
    description: z.string().trim().max(MAX_DESCRIPTION, { error: CARD_ENTRY_MESSAGES.descriptionLength }),
    amount: moneySchema({ requiredMessage: CARD_ENTRY_MESSAGES.amount }),
    date: paymentDateSchema(CARD_ENTRY_MESSAGES.chargeDate),
    category: categorySchema,
  })
  .refine(({ kind, description }) => kind !== CARD_ENTRY_TEXTS.chargeOther || description !== "", {
    path: ["description"],
    error: CARD_ENTRY_MESSAGES.description,
    when: () => true,
  });

export type ChargeValues = z.output<typeof chargeSchema>;

export type RefundInput = { amount: NumberFieldValue; date: string; category: string | null };
export type RefundValues = { amount: number; date: string; category: string | null };

export function refundSchema(withCategory: boolean) {
  return z.object({
    amount: moneySchema({ requiredMessage: CARD_ENTRY_MESSAGES.amount }),
    date: paymentDateSchema(CARD_ENTRY_MESSAGES.refundDate),
    category: withCategory ? categorySchema : z.string().nullable(),
  });
}

export const carrySchema = z.object({
  parts: z.string().transform((text, context) => {
    const parts = cardInstallmentsOf(text);
    if (parts !== null) return parts;
    context.addIssue({ code: "custom", message: CARD_ENTRY_MESSAGES.parts });
    return z.NEVER;
  }),
});

export type CarryInput = z.input<typeof carrySchema>;
export type CarryValues = z.output<typeof carrySchema>;
