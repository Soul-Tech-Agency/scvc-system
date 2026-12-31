import { z } from "zod";

import { moneySchema, optionalMoneySchema, type NumberFieldValue } from "@/lib/form-schemas";

import { paymentDateSchema } from "./payment-date";

export const CARD_BILL_MESSAGES = {
  account: "Escolha a conta.",
  amount: "Informe o valor.",
  overpaid: "O valor passa do que falta pagar desta fatura.",
  date: "Informe a data do pagamento.",
  interestCategory: "Escolha a categoria dos juros.",
};

export type CardBillPaymentInput = {
  account: string | null;
  amount: NumberFieldValue;
  date: string;
  interest: NumberFieldValue;
  interest_category: string | null;
};

export function cardBillPaymentSchema(open: number) {
  return z
    .object({
      account: z.string({ error: CARD_BILL_MESSAGES.account }).nullable().pipe(z.string({ error: CARD_BILL_MESSAGES.account })),
      amount: moneySchema({ requiredMessage: CARD_BILL_MESSAGES.amount }).refine((amount) => amount <= open, {
        error: CARD_BILL_MESSAGES.overpaid,
      }),
      date: paymentDateSchema(CARD_BILL_MESSAGES.date),
      interest: optionalMoneySchema({ positive: false }).transform((interest) => interest ?? 0),
      interest_category: z.string().nullable(),
    })
    .superRefine(({ interest, interest_category }, context) => {
      if (interest === 0 || interest_category !== null) return;
      context.addIssue({ code: "custom", path: ["interest_category"], message: CARD_BILL_MESSAGES.interestCategory });
    });
}

export type CardBillPaymentValues = z.output<ReturnType<typeof cardBillPaymentSchema>>;
