import { z } from "zod";

import { DATE_MESSAGES, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { isCalendarDate } from "@/lib/validators";

export const SHORTFALL_MESSAGES = {
  fee: "Informe a taxa por saca.",
  feePositive: "Informe um valor maior que zero.",
  due: "Informe o vencimento.",
  dueBeforeToday: "O vencimento não pode ser antes de hoje.",
  reason: "Informe o motivo da dispensa.",
  reasonLong: "Use no máximo 500 caracteres.",
};

export const DISMISS_REASON_MAX = 500;

export type ApproveChargeInput = { fee: NumberFieldValue; due: string };
export type ApproveChargeValues = { fee_per_sack?: number; due_on: string };

export function approveChargeSchema({ currentFee, today }: { currentFee: number | null; today: string }) {
  return z
    .object({ fee: z.custom<NumberFieldValue>(), due: z.string() })
    .transform((values, context): ApproveChargeValues => {
      let failed = false;
      const add = (path: string, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values });
      };
      const fee = values.fee;
      if (isInvalidNumber(fee)) add("fee", fee.invalid);
      else if (fee === null) add("fee", SHORTFALL_MESSAGES.fee);
      else if (fee <= 0) add("fee", SHORTFALL_MESSAGES.feePositive);
      const due = values.due.trim();
      if (due === "") add("due", SHORTFALL_MESSAGES.due);
      else if (!isCalendarDate(due)) add("due", DATE_MESSAGES.invalid);
      else if (due < today) add("due", SHORTFALL_MESSAGES.dueBeforeToday);
      if (failed || typeof fee !== "number") return z.NEVER;
      return fee === currentFee ? { due_on: due } : { fee_per_sack: fee, due_on: due };
    });
}

export type DismissChargeInput = { reason: string };
export type DismissChargeValues = { reason: string };

export const dismissChargeSchema = z
  .object({ reason: z.string() })
  .transform((values, context): DismissChargeValues => {
    const reason = values.reason.trim();
    if (reason === "") {
      context.addIssue({ code: "custom", message: SHORTFALL_MESSAGES.reason, path: ["reason"], input: values });
      return z.NEVER;
    }
    if ([...reason].length > DISMISS_REASON_MAX) {
      context.addIssue({ code: "custom", message: SHORTFALL_MESSAGES.reasonLong, path: ["reason"], input: values });
      return z.NEVER;
    }
    return { reason };
  });
