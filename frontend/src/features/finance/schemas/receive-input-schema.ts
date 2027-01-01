import { z } from "zod";

import {
  DATE_MESSAGES,
  QUANTITY_MESSAGES,
  dateSchema,
  isInvalidNumber,
  type NumberFieldValue,
} from "@/lib/form-schemas";

import { INPUT_PURCHASE_MESSAGES } from "./input-purchase-schema";

export const RECEIVE_INPUT_MESSAGES = {
  date: "Informe a data do recebimento.",
  items: "Informe a quantidade de pelo menos um item.",
  reason: "Informe o motivo do que veio a mais.",
};

export type ReceiveInputInput = { date: string; quantities: NumberFieldValue[]; reason: string };

export type ReceiveInputValues = {
  received_on: string;
  items: { line: number; quantity: number }[];
  excess_reason?: string;
};

export type ReceivableLine = { line: number; missing: number; isOpen: boolean };

const receivedOn = dateSchema({ requiredMessage: RECEIVE_INPUT_MESSAGES.date });

export function isCompleteDate(value: string): boolean {
  return receivedOn.safeParse(value).success;
}

export function excessOf(value: NumberFieldValue | undefined, { missing, isOpen }: ReceivableLine): number {
  return isOpen && typeof value === "number" ? Math.max(value - missing, 0) : 0;
}

function quantityProblem(value: NumberFieldValue): string | null {
  if (isInvalidNumber(value)) return value.invalid;
  return value !== null && value <= 0 ? QUANTITY_MESSAGES.positive : null;
}

export function receiveInputSchema(today: string, lines: readonly ReceivableLine[]) {
  return z
    .object({ date: z.string(), quantities: z.array(z.custom<NumberFieldValue>()), reason: z.string() })
    .transform((values, context): ReceiveInputValues => {
      const issues: { path: (string | number)[]; message: string }[] = [];
      const date = receivedOn.safeParse(values.date);
      if (!date.success) {
        issues.push({ path: ["date"], message: date.error.issues[0]?.message ?? DATE_MESSAGES.invalid });
      } else if (date.data > today) issues.push({ path: ["date"], message: INPUT_PURCHASE_MESSAGES.future });

      const items: ReceiveInputValues["items"] = [];
      let typed = 0;
      let excess = 0;
      lines.forEach((line, index) => {
        const value = values.quantities[index] ?? null;
        if (!line.isOpen || value === null) return;
        typed += 1;
        const message = quantityProblem(value);
        if (message) issues.push({ path: ["quantities", index], message });
        else if (typeof value === "number") items.push({ line: line.line, quantity: value });
        excess += excessOf(value, line);
      });
      if (typed === 0) {
        const first = lines.findIndex((line) => line.isOpen);
        issues.push({ path: ["quantities", first], message: RECEIVE_INPUT_MESSAGES.items });
      }
      const reason = values.reason.trim();
      if (excess > 0 && reason === "") issues.push({ path: ["reason"], message: RECEIVE_INPUT_MESSAGES.reason });

      for (const issue of issues) context.addIssue({ code: "custom", input: values, ...issue });
      if (issues.length > 0 || !date.success) return z.NEVER;
      return { received_on: date.data, items, ...(excess > 0 ? { excess_reason: reason } : {}) };
    });
}
