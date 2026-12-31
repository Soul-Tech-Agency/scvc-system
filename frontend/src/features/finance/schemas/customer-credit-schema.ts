import { z } from "zod";

import { moneySchema, type NumberFieldValue } from "@/lib/form-schemas";

import { paymentDateSchema } from "./payment-date";

export const CUSTOMER_CREDIT_MESSAGES = {
  amount: "Informe o valor.",
  overBalance: "O valor passa do que resta do crédito.",
  overOpen: "O valor passa do que está em aberto nesta conta.",
  account: "Escolha a conta.",
  date: "Informe a data da devolução.",
};

const amountSchema = (balance: number) =>
  moneySchema({ requiredMessage: CUSTOMER_CREDIT_MESSAGES.amount }).refine((amount) => amount <= balance, {
    error: CUSTOMER_CREDIT_MESSAGES.overBalance,
  });

export type SpendCreditInput = { amount: NumberFieldValue };

export function spendCreditSchema(balance: number, open: number) {
  return z.object({
    amount: amountSchema(balance).refine((amount) => amount <= open, { error: CUSTOMER_CREDIT_MESSAGES.overOpen }),
  });
}

export type SpendCreditValues = z.output<ReturnType<typeof spendCreditSchema>>;

export type ReturnCreditInput = { amount: NumberFieldValue; date: string; account: string | null };

export function returnCreditSchema(balance: number) {
  return z.object({
    amount: amountSchema(balance),
    date: paymentDateSchema(CUSTOMER_CREDIT_MESSAGES.date),
    account: z
      .string({ error: CUSTOMER_CREDIT_MESSAGES.account })
      .nullable()
      .pipe(z.string({ error: CUSTOMER_CREDIT_MESSAGES.account })),
  });
}

export type ReturnCreditValues = z.output<ReturnType<typeof returnCreditSchema>>;
