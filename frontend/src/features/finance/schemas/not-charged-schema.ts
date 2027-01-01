import { z } from "zod";

import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { isCalendarDate } from "@/lib/validators";

export const REASON_MIN = 10;
export const REASON_MAX = 200;

export const NOT_CHARGED_MESSAGES = {
  amount: "Informe o valor.",
  positive: "Informe um valor maior que zero.",
  exceeds: "O valor passa do que está em aberto.",
  date: "Informe a data.",
  dateInvalid: "Informe uma data válida.",
  future: "A data não pode ser depois de hoje.",
  reason: "Escreva o motivo para Não cobrar (pelo menos 10 caracteres).",
  reverseReason: "Escreva o motivo do estorno (pelo menos 10 caracteres).",
  tooLong: "Use no máximo 200 caracteres.",
};

export function oneParagraph(text: string): string {
  return text.replace(/[\r\n\u2028\u2029]+/g, " ");
}

export function characterCount(text: string): number {
  return [...text].length;
}

function reasonIssue(value: string, shortMessage: string): string | null {
  const length = characterCount(value.trim());
  if (length < REASON_MIN) return shortMessage;
  if (length > REASON_MAX) return NOT_CHARGED_MESSAGES.tooLong;
  return null;
}

export type NotChargedFormInput = { amount: NumberFieldValue; date: string; reason: string };
export type NotChargedFormValues = { amount: number; settled_on: string; reason: string };

export function notChargedSchema({ openAmount, today }: { openAmount: number; today: string }) {
  return z
    .object({ amount: z.custom<NumberFieldValue>(), date: z.string(), reason: z.string() })
    .transform((values, context): NotChargedFormValues => {
      let failed = false;
      const add = (path: keyof NotChargedFormInput, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values[path] });
      };
      const { amount } = values;
      if (amount === null) add("amount", NOT_CHARGED_MESSAGES.amount);
      else if (isInvalidNumber(amount)) add("amount", amount.invalid);
      else if (amount <= 0) add("amount", NOT_CHARGED_MESSAGES.positive);
      else if (amount > openAmount) add("amount", NOT_CHARGED_MESSAGES.exceeds);
      const date = values.date.trim();
      if (date === "") add("date", NOT_CHARGED_MESSAGES.date);
      else if (!isCalendarDate(date)) add("date", NOT_CHARGED_MESSAGES.dateInvalid);
      else if (date > today) add("date", NOT_CHARGED_MESSAGES.future);
      const reason = reasonIssue(values.reason, NOT_CHARGED_MESSAGES.reason);
      if (reason) add("reason", reason);
      if (failed || typeof amount !== "number") return z.NEVER;
      return { amount, settled_on: date, reason: values.reason.trim() };
    });
}

export type ReverseNotChargedFormInput = { reason: string };
export type ReverseNotChargedFormValues = { reason: string };

export function reasonSchema(shortMessage: string) {
  return z.object({ reason: z.string() }).transform((values, context): ReverseNotChargedFormValues => {
    const issue = reasonIssue(values.reason, shortMessage);
    if (issue) {
      context.addIssue({ code: "custom", message: issue, path: ["reason"], input: values.reason });
      return z.NEVER;
    }
    return { reason: values.reason.trim() };
  });
}

export const reverseNotChargedSchema = reasonSchema(NOT_CHARGED_MESSAGES.reverseReason);

export function missingCharacters(reason: string): string | null {
  const length = characterCount(reason.trim());
  if (length === 0 || length >= REASON_MIN) return null;
  const missing = REASON_MIN - length;
  return missing === 1 ? "Falta 1 caractere." : `Faltam ${missing} caracteres.`;
}
