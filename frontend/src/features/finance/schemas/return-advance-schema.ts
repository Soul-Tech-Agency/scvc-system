import { z } from "zod";

import { MONEY_MESSAGES, moneySchema, type NumberFieldValue } from "@/lib/form-schemas";
import { formatDate, formatMoney } from "@/lib/formatters";

import type { ContractAdvance } from "../api/contract-advances";
import { CONTRACT_ADVANCE_MESSAGES } from "./contract-advance-schema";
import { DEDUCT_ADVANCE_MESSAGES } from "./deduct-advance-schema";
import { paymentDateSchema } from "./payment-date";

export type ReturnAdvanceInput = { amount: NumberFieldValue; date: string; account: string | null };

export function overOldestText(balance: number): string {
  return `Cada devolução é de um adiantamento, começando pelo mais antigo, que tem ${formatMoney(balance)} de saldo. Registre esse valor e depois o resto em outra devolução.`;
}

export function beforeAdvanceText(paidOn: string): string {
  return `O adiantamento é de ${formatDate(paidOn)}, e a devolução não pode ser antes dele. Confira a data.`;
}

export function returnAdvanceSchema(balance: number, oldest: Pick<ContractAdvance, "balance" | "paid_on"> | null) {
  return z.object({
    amount: moneySchema({ requiredMessage: MONEY_MESSAGES.positive }).superRefine((amount, context) => {
      if (amount > balance) context.addIssue({ code: "custom", message: DEDUCT_ADVANCE_MESSAGES.overBalance });
      else if (oldest && amount > oldest.balance) {
        context.addIssue({ code: "custom", message: overOldestText(oldest.balance) });
      }
    }),
    date: paymentDateSchema(CONTRACT_ADVANCE_MESSAGES.date).superRefine((date, context) => {
      if (oldest && date < oldest.paid_on) {
        context.addIssue({ code: "custom", message: beforeAdvanceText(oldest.paid_on) });
      }
    }),
    account: z
      .string({ error: CONTRACT_ADVANCE_MESSAGES.account })
      .nullable()
      .pipe(z.string({ error: CONTRACT_ADVANCE_MESSAGES.account })),
  });
}

export type ReturnAdvanceValues = z.output<ReturnType<typeof returnAdvanceSchema>>;
