import { z } from "zod";

import { moneySchema, type NumberFieldValue } from "@/lib/form-schemas";

import { TEXT_TOO_LONG, isTooLong } from "../lib/text-limits";
import { paymentDateSchema } from "./payment-date";

export const CONTRACT_ADVANCE_MESSAGES = {
  amount: "Informe o valor.",
  date: "Informe a data.",
  account: "Escolha a conta.",
};

export type ContractAdvanceInput = { amount: NumberFieldValue; date: string; account: string | null; notes: string };

export const contractAdvanceSchema = z.object({
  amount: moneySchema({ requiredMessage: CONTRACT_ADVANCE_MESSAGES.amount }),
  date: paymentDateSchema(CONTRACT_ADVANCE_MESSAGES.date),
  account: z
    .string({ error: CONTRACT_ADVANCE_MESSAGES.account })
    .nullable()
    .pipe(z.string({ error: CONTRACT_ADVANCE_MESSAGES.account })),
  notes: z
    .string()
    .trim()
    .refine((text) => !isTooLong(text), TEXT_TOO_LONG)
    .transform((text) => text.replace(/\s+/g, " ")),
});

export type ContractAdvanceValues = z.output<typeof contractAdvanceSchema>;
