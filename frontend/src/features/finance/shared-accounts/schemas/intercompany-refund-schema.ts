import { z } from "zod";

import { moneySchema, type NumberFieldValue } from "@/lib/form-schemas";

import { paymentDateSchema } from "../../schemas/payment-date";
import { REFUND_TEXTS } from "../texts";

export type IntercompanyRefundInput = { amount: NumberFieldValue; date: string };

export function intercompanyRefundSchema(left: number, paidOn: string) {
  return z.object({
    amount: moneySchema({ requiredMessage: REFUND_TEXTS.amountRequired }).refine((amount) => amount <= left, {
      error: REFUND_TEXTS.overLimit,
    }),
    date: paymentDateSchema(REFUND_TEXTS.dateRequired).refine((date) => date >= paidOn, {
      error: REFUND_TEXTS.beforePayment,
    }),
  });
}

export type IntercompanyRefundValues = z.output<ReturnType<typeof intercompanyRefundSchema>>;
