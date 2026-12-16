import { z } from "zod";

import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { isCalendarDate } from "@/lib/validators";

import { ENCONTRO_MESSAGES } from "../lib/encontro-texts";
import { REASON_MAX, characterCount } from "./not-charged-schema";

export type EncontroFormInput = {
  installment: string;
  candidate: string;
  amount: NumberFieldValue;
  date: string;
  reason: string;
};

export type EncontroFormValues = {
  installment: number;
  candidate: string;
  amount: number;
  settled_on: string;
  reason: string;
};

export type EncontroLimits = { today: string; floor: string | null; maxAmount: number | null };

export function encontroSchema(limitsOf: (values: Pick<EncontroFormInput, "installment" | "candidate">) => EncontroLimits) {
  return z
    .object({
      installment: z.string(),
      candidate: z.string(),
      amount: z.custom<NumberFieldValue>(),
      date: z.string(),
      reason: z.string(),
    })
    .transform((values, context): EncontroFormValues => {
      const { today, floor, maxAmount } = limitsOf(values);
      let failed = false;
      const add = (path: keyof EncontroFormInput, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values[path] });
      };
      const installment = Number(values.installment);
      if (values.installment === "" || !Number.isInteger(installment)) add("installment", ENCONTRO_MESSAGES.installment);
      if (values.candidate === "") add("candidate", ENCONTRO_MESSAGES.candidate);
      const { amount } = values;
      if (amount === null) add("amount", ENCONTRO_MESSAGES.amount);
      else if (isInvalidNumber(amount)) add("amount", amount.invalid);
      else if (amount <= 0) add("amount", ENCONTRO_MESSAGES.positive);
      else if (maxAmount !== null && amount > maxAmount) add("amount", ENCONTRO_MESSAGES.exceeds);
      const date = values.date.trim();
      if (date === "") add("date", ENCONTRO_MESSAGES.date);
      else if (!isCalendarDate(date)) add("date", ENCONTRO_MESSAGES.dateInvalid);
      else if (date > today) add("date", ENCONTRO_MESSAGES.future);
      else if (floor !== null && date < floor) add("date", ENCONTRO_MESSAGES.beforeIssue);
      const reason = values.reason.trim();
      if (reason === "") add("reason", ENCONTRO_MESSAGES.reason);
      else if (characterCount(reason) > REASON_MAX) add("reason", ENCONTRO_MESSAGES.tooLong);
      if (failed || typeof amount !== "number") return z.NEVER;
      return { installment, candidate: values.candidate, amount, settled_on: date, reason };
    });
}
