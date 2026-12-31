import { addMonths } from "@/lib/month";

import type { MonthAccount, MonthDetail, MonthSummary, ReopenedMonths } from "../api/types";
import { DIALOG_TEXTS } from "./texts";

export function alsoReopens({
  accountName,
  month,
  preview,
  withFunrural,
}: {
  accountName: string;
  month: string;
  preview: ReopenedMonths | null;
  withFunrural: boolean;
}): string[] {
  if (!preview) return [];
  const accountMonths = preview.account_months
    .filter((later) => later !== month)
    .map((later) => DIALOG_TEXTS.alsoAccount(accountName, later));
  const companyMonths = preview.company_months.map((candidate) =>
    DIALOG_TEXTS.alsoMonth(candidate, DIALOG_TEXTS.alsoMonthDetail(withFunrural)),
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

export function lastClosedMonth(rows: readonly MonthSummary[]): string | null {
  return [...rows].filter((row) => row.state === "closed").sort((a, b) => b.month.localeCompare(a.month))[0]?.month ?? null;
}

export function oldestMonth(rows: readonly MonthSummary[]): string | null {
  return [...rows].sort((a, b) => a.month.localeCompare(b.month))[0]?.month ?? null;
}

export function nextMonthToClose(lastClosed: string | null, firstMonth: string | null): string | null {
  return lastClosed ? addMonths(lastClosed, 1) : firstMonth;
}
