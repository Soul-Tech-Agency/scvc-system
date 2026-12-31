import { z } from "zod";

import { dateSchema, moneySchema, type NumberFieldValue } from "@/lib/form-schemas";

import { REFUND_TEXTS } from "../texts";

export type IntercompanyRefundInput = { amount: NumberFieldValue; date: string };

export function intercompanyRefundSchema(left: number, paidOn: string) {
  return z.object({
    amount: moneySchema({ requiredMessage: REFUND_TEXTS.amountRequired }).refine((amount) => amount <= left, {
      error: REFUND_TEXTS.overLimit,
    }),
    date: dateSchema({ requiredMessage: REFUND_TEXTS.dateRequired }).refine((date) => date >= paidOn, {
      error: REFUND_TEXTS.beforePayment,
    }),
  });
}

export type IntercompanyRefundValues = z.output<ReturnType<typeof intercompanyRefundSchema>>;
