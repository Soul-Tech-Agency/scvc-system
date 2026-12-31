import { ApiError, isApiError } from "@/lib/api/api-error";
import { isYearMonth } from "@/lib/month";

import type { PeriodScope } from "../api/types";
import { RECONCILIATION_TEXTS } from "./texts";

export const PERIOD_CLOSED = "period_closed";
export const PERIOD_NOT_RECONCILED = "period_not_reconciled";
export const MONTH_ACCOUNTS_OPEN = "month_accounts_open";

export type OpenAccount = { id: string; name: string };

const LINE_ENDED_CODES: readonly string[] = [PERIOD_CLOSED, "already_matched", "statement_line_gone"];

const SCOPES: readonly PeriodScope[] = ["account", "month", "intercompany"];

export type PeriodLock = {
  message: string;
  scope: PeriodScope | null;
  month: string | null;
  accountId: string | null;
};

function textOf(value: unknown): string | null {
  return typeof value === "string" && value !== "" ? value : null;
}

function monthOf(value: unknown): string | null {
  return typeof value === "string" && isYearMonth(value) ? value : null;
}

export function periodLockOf(error: unknown): PeriodLock | null {
  if (!isApiError(error) || error.code !== PERIOD_CLOSED) return null;
  const { scope, month, account_id } = error.details;
  return {
    message: error.message,
    scope: SCOPES.find((value) => value === scope) ?? null,
    month: monthOf(month),
    accountId: textOf(account_id),
  };
}

export function lineCannotBePosted(error: unknown): boolean {
  return isApiError(error) && LINE_ENDED_CODES.includes(error.code);
}

export function lockMonthLink(lock: PeriodLock): string | null {
  return lock.scope === "account" || lock.scope === "month" ? lock.month : null;
}

export function errorMonth(error: unknown, code: string): string | null {
  return isApiError(error) && error.code === code ? monthOf(error.details.month) : null;
}

export function notReconciledText(error: unknown): string | null {
  if (!isApiError(error) || error.code !== PERIOD_NOT_RECONCILED) return null;
  const { differences, difference_cents } = error.details;
  if (typeof differences === "number" && differences > 0) return RECONCILIATION_TEXTS.differences(differences);
  if (typeof difference_cents === "number" && difference_cents !== 0) {
    return RECONCILIATION_TEXTS.balanceDiffers(Math.abs(difference_cents));
  }
  return null;
}

export function withMessage(error: ApiError, message: string): ApiError {
  return new ApiError({
    status: error.status,
    code: error.code,
    message,
    field: error.field,
    reason: error.reason,
    details: error.details,
  });
}

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function isOpenAccount(value: unknown): value is OpenAccount {
  if (typeof value !== "object" || value === null) return false;
  const { id, name } = value as Record<string, unknown>;
  return typeof id === "string" && UUID.test(id) && typeof name === "string" && name.trim() !== "";
}

export function openAccountsOf(error: unknown): OpenAccount[] {
  if (!isApiError(error) || error.code !== MONTH_ACCOUNTS_OPEN) return [];
  const accounts = error.details.open_accounts;
  return Array.isArray(accounts) ? accounts.filter(isOpenAccount) : [];
}
