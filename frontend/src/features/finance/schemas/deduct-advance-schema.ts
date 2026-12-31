import { z } from "zod";

import { MONEY_MESSAGES, moneySchema, type NumberFieldValue } from "@/lib/form-schemas";

export const DEDUCT_ADVANCE_MESSAGES = {
  overBalance: "O valor passa do saldo do adiantamento.",
  overOpen: "O valor passa do que falta nesta conta.",
};

export type DeductAdvanceInput = { amount: NumberFieldValue };

export function deductAdvanceSchema(balance: number, open: number) {
  return z.object({
    amount: moneySchema({ requiredMessage: MONEY_MESSAGES.positive })
      .refine((amount) => amount <= balance, { error: DEDUCT_ADVANCE_MESSAGES.overBalance })
      .refine((amount) => amount <= open, { error: DEDUCT_ADVANCE_MESSAGES.overOpen }),
  });
}

export type DeductAdvanceValues = z.output<ReturnType<typeof deductAdvanceSchema>>;
