import type { SalaryLaunch } from "./salary";
import type { UpdateEmployeeBody } from "./employees";

export type PaidMonth = {
  reference_month: string;
  paid_amount: number | null;
  missing_amount: number | null;
  several_salaries: boolean;
};

export type PaidAtOldAmount = {
  months: PaidMonth[];
  total_missing: number;
};

export type SalaryChange = {
  changedMonths: string[];
  paidAtOldAmount: PaidAtOldAmount | null;
};

export type UpdateEmployeeWithStart = UpdateEmployeeBody & { salary_starts_reference_month?: string | null };

export function pendingAmountOf(launch: SalaryLaunch): number | null {
  const value = (launch as SalaryLaunch & { pending_amount?: number | null }).pending_amount;
  return typeof value === "number" ? value : null;
}

export const NO_SALARY_CHANGE: SalaryChange = { changedMonths: [], paidAtOldAmount: null };

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function paidMonthOf(value: unknown): PaidMonth | null {
  if (!isRecord(value) || typeof value.reference_month !== "string") return null;
  return {
    reference_month: value.reference_month,
    paid_amount: typeof value.paid_amount === "number" ? value.paid_amount : null,
    missing_amount: typeof value.missing_amount === "number" ? value.missing_amount : null,
    several_salaries: value.several_salaries === true,
  };
}

function paidAtOldAmountOf(value: unknown): PaidAtOldAmount | null {
  if (!isRecord(value) || !Array.isArray(value.months)) return null;
  const months = value.months.map(paidMonthOf).filter((month): month is PaidMonth => month !== null);
  if (months.length === 0) return null;
  return { months, total_missing: typeof value.total_missing === "number" ? value.total_missing : 0 };
}

export function salaryChangeOf(answer: unknown): SalaryChange {
  if (!isRecord(answer)) return NO_SALARY_CHANGE;
  const holders = [answer.data, answer].filter(isRecord);
  const holder = holders.find((each) => "paid_at_old_amount" in each || "amount_changed_months" in each);
  if (!holder) return NO_SALARY_CHANGE;
  const months = Array.isArray(holder.amount_changed_months)
    ? holder.amount_changed_months.filter((month): month is string => typeof month === "string")
    : [];
  return { changedMonths: months, paidAtOldAmount: paidAtOldAmountOf(holder.paid_at_old_amount) };
}
