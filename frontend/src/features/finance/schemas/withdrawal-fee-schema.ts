import { z } from "zod";

import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";

export const WITHDRAWAL_FEE_MESSAGES = {
  fee: "Informe a taxa. Use R$ 0,00 para não cobrar.",
};

export type WithdrawalFeeInput = { fee: NumberFieldValue };

export type WithdrawalFeeValues = { fee_per_sack: number };

export const withdrawalFeeSchema = z
  .object({ fee: z.custom<NumberFieldValue>() })
  .transform((values, context): WithdrawalFeeValues => {
    const fee = values.fee;
    if (fee === null || (typeof fee === "number" && fee < 0)) {
      context.addIssue({ code: "custom", message: WITHDRAWAL_FEE_MESSAGES.fee, path: ["fee"], input: fee });
      return z.NEVER;
    }
    if (isInvalidNumber(fee)) {
      context.addIssue({ code: "custom", message: fee.invalid, path: ["fee"], input: fee });
      return z.NEVER;
    }
    return { fee_per_sack: fee };
  });
