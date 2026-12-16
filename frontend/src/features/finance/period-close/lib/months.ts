import type { MonthAccount, MonthDetail, ReopenedMonths } from "../api/types";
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
  const companyMonths = preview.company_months.map((candidate, index) =>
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
