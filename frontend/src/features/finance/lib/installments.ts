import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { addDays } from "@/lib/period";
import { isCalendarDate } from "@/lib/validators";

export type InstallmentInput = { due_on: string; amount: NumberFieldValue };

export const MAX_INSTALLMENTS = 60;
export const DEFAULT_INTERVAL_DAYS = 30;

export function amountOf(value: NumberFieldValue): number | null {
  return typeof value === "number" && !isInvalidNumber(value) ? value : null;
}

export function splitTotal(total: number, count: number): number[] {
  const base = Math.floor(total / count);
  const leftover = total - base * count;
  return Array.from({ length: count }, (_, index) => (index === 0 ? base + leftover : base));
}

export function divideInstallments({
  total,
  count,
  intervalDays,
  firstDueOn,
}: {
  total: number | null;
  count: number;
  intervalDays: number;
  firstDueOn: string;
}): InstallmentInput[] {
  const amounts = total === null ? null : splitTotal(total, count);
  return Array.from({ length: count }, (_, index) => ({
    due_on: addDays(firstDueOn, index * intervalDays),
    amount: amounts ? amounts[index] : null,
  }));
}

export function installmentsSum(rows: readonly InstallmentInput[]): number {
  return rows.reduce((sum, row) => sum + (amountOf(row.amount) ?? 0), 0);
}

export function nextInstallment(
  rows: readonly InstallmentInput[],
  total: number | null,
  fallbackDueOn: string,
): InstallmentInput {
  const dates = rows.map((row) => row.due_on).filter(isCalendarDate).sort();
  const last = dates.at(-1);
  const missing = total === null ? 0 : total - installmentsSum(rows);
  return {
    due_on: last ? addDays(last, DEFAULT_INTERVAL_DAYS) : fallbackDueOn,
    amount: missing > 0 ? missing : null,
  };
}

export function dueDateOrder(rows: readonly InstallmentInput[]): number[] | null {
  if (!rows.every((row) => isCalendarDate(row.due_on))) return null;
  return rows
    .map((row, index) => ({ due: row.due_on, index }))
    .sort((a, b) => (a.due === b.due ? a.index - b.index : a.due < b.due ? -1 : 1))
    .map((entry) => entry.index);
}

export type SumState =
  | { kind: "match" }
  | { kind: "missing"; difference: number }
  | { kind: "over"; difference: number }
  | { kind: "open" };

export function sumState(sum: number, expected: number | null): SumState {
  if (expected === null) return { kind: "open" };
  if (sum === expected) return { kind: "match" };
  return sum < expected
    ? { kind: "missing", difference: expected - sum }
    : { kind: "over", difference: sum - expected };
}
