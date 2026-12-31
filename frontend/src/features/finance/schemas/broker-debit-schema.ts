import { z } from "zod";

import { dateSchema } from "@/lib/form-schemas";
import { todayInBrasilia } from "@/lib/period";

import { reasonSchema } from "./not-charged-schema";

export const BROKER_DEBIT_MESSAGES = {
  due: "Informe o vencimento.",
  dueBeforeToday: "O vencimento não pode ser antes de hoje.",
  reason: "Escreva o motivo da recusa (pelo menos 10 caracteres).",
};

export type ConfirmDebitFields = { due_on: string };
export type DeclineDebitFields = { reason: string };

export const confirmDebitSchema = z.object({
  due_on: dateSchema({ requiredMessage: BROKER_DEBIT_MESSAGES.due }).refine((date) => date >= todayInBrasilia(), {
    error: BROKER_DEBIT_MESSAGES.dueBeforeToday,
  }),
});

export const declineDebitSchema = reasonSchema(BROKER_DEBIT_MESSAGES.reason);
