import { addMonths } from "@/lib/month";

import type { HistoryEntry, MonthAccount, MonthDetail } from "../api/types";
import { DIALOG_TEXTS } from "./texts";

export function monthsFrom(from: string, to: string): string[] {
  const months: string[] = [];
  for (let month = from; month <= to; month = addMonths(month, 1)) months.push(month);
  return months;
}

export function alsoReopens({
  accountName,
  month,
  lastClosedMonth,
  closedCompanyMonths,
  withFunrural,
}: {
  accountName: string;
  month: string;
  lastClosedMonth: string | null;
  closedCompanyMonths: ReadonlySet<string>;
  withFunrural: boolean;
}): string[] {
  const last = lastClosedMonth && lastClosedMonth > month ? lastClosedMonth : month;
  const accountMonths = monthsFrom(addMonths(month, 1), last).map((later) =>
    DIALOG_TEXTS.alsoAccount(accountName, later),
  );
  const companyMonths = monthsFrom(month, last)
    .filter((candidate) => closedCompanyMonths.has(candidate))
    .map((candidate, index) =>
      DIALOG_TEXTS.alsoMonth(candidate, index === 0 ? DIALOG_TEXTS.alsoMonthDetail(withFunrural) : null),
    );
  return [...accountMonths, ...companyMonths];
}

export function requiredAccounts(detail: MonthDetail): MonthAccount[] {
  return detail.accounts.filter((row) => row.required);
}

export function closedCount(detail: MonthDetail): number {
  return requiredAccounts(detail).filter((row) => row.state === "closed").length;
}

export function openRequired(detail: MonthDetail): MonthAccount[] {
  return requiredAccounts(detail).filter((row) => row.state !== "closed");
}

export function isLastOpenAccount(detail: MonthDetail | undefined, accountId: string): boolean {
  if (!detail) return false;
  const open = openRequired(detail);
  return open.length === 1 && open[0]?.account.id === accountId;
}

export function lastCloseOf(history: readonly HistoryEntry[], accountName: string): HistoryEntry | null {
  return history.find((entry) => entry.kind === "account_closed" && entry.account_name === accountName) ?? null;
}

export function orderBlock(row: MonthAccount, month: string): { kind: "first" } | { kind: "order"; month: string } | null {
  if (!row.first_close_month) return { kind: "first" };
  if (row.first_close_month === month) return null;
  const previous = addMonths(month, -1);
  if (row.last_closed_month !== null && row.last_closed_month >= previous) return null;
  const next = row.last_closed_month ? addMonths(row.last_closed_month, 1) : row.first_close_month;
  return { kind: "order", month: next < month ? next : previous };
}
