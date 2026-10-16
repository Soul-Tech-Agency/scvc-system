import { isInvalidNumber, DATE_MESSAGES } from "@/lib/form-schemas";
import { formatMoney } from "@/lib/formatters";
import { isCalendarDate } from "@/lib/validators";

import {
  installmentsSum,
  type InstallmentInput,
} from "../lib/installments";

export const INSTALLMENTS_ROOT = "root";

export const INSTALLMENT_MESSAGES = {
  dueRequired: (number: number) => `Informe o vencimento da parcela ${number}.`,
  dueInvalid: DATE_MESSAGES.invalid,
  amountRequired: (number: number) => `Informe o valor da parcela ${number}.`,
  amountPositive: "O valor da parcela deve ser maior que zero.",
  sum: (total: number) => `A soma das parcelas deve ser igual a ${formatMoney(total)}.`,
};

export type InstallmentValue = { due_on: string; amount: number };

export type InstallmentIssue = { path: (string | number)[]; message: string };

export function installmentIssues(
  rows: readonly InstallmentInput[],
  expectedTotal: number | null,
): InstallmentIssue[] {
  const issues: InstallmentIssue[] = [];
  rows.forEach((row, index) => {
    const number = index + 1;
    const due = row.due_on.trim();
    if (due === "") issues.push({ path: [index, "due_on"], message: INSTALLMENT_MESSAGES.dueRequired(number) });
    else if (!isCalendarDate(due)) issues.push({ path: [index, "due_on"], message: INSTALLMENT_MESSAGES.dueInvalid });
    const amount = row.amount;
    if (amount === null) {
      issues.push({ path: [index, "amount"], message: INSTALLMENT_MESSAGES.amountRequired(number) });
    } else if (isInvalidNumber(amount)) {
      issues.push({ path: [index, "amount"], message: amount.invalid });
    } else if (amount <= 0) {
      issues.push({ path: [index, "amount"], message: INSTALLMENT_MESSAGES.amountPositive });
    }
  });
  if (expectedTotal !== null && installmentsSum(rows) !== expectedTotal) {
    issues.push({ path: [INSTALLMENTS_ROOT], message: INSTALLMENT_MESSAGES.sum(expectedTotal) });
  }
  return issues;
}

export function installmentValues(rows: readonly InstallmentInput[]): InstallmentValue[] {
  return rows.map((row) => ({
    due_on: row.due_on.trim(),
    amount: typeof row.amount === "number" ? row.amount : 0,
  }));
}

export function sameInstallments(
  a: readonly InstallmentValue[],
  b: readonly InstallmentValue[],
): boolean {
  return (
    a.length === b.length &&
    a.every((row, index) => row.due_on === b[index]?.due_on && row.amount === b[index]?.amount)
  );
}
