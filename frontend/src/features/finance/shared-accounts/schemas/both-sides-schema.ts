import { z } from "zod";

import { moneySchema, type NumberFieldValue } from "@/lib/form-schemas";

import { paymentDateSchema } from "../../schemas/payment-date";
import { BOTH_SIDES_TEXTS } from "../texts";

export type BothSidesInput = {
  amount: NumberFieldValue;
  date: string;
  account: string | null;
  otherAccount: string | null;
};

function accountSchema() {
  return z
    .string()
    .nullable()
    .transform((value) => value ?? "")
    .refine((value) => value !== "", { error: BOTH_SIDES_TEXTS.accountRequired });
}

export function bothSidesSchema(open: number) {
  return z.object({
    amount: moneySchema({ requiredMessage: BOTH_SIDES_TEXTS.amountRequired }).refine((amount) => amount <= open, {
      error: BOTH_SIDES_TEXTS.overOpen,
    }),
    date: paymentDateSchema(BOTH_SIDES_TEXTS.dateRequired),
    account: accountSchema(),
    otherAccount: accountSchema(),
  });
}

export type BothSidesValues = z.output<ReturnType<typeof bothSidesSchema>>;
