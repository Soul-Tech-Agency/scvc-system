import type { components } from "@/lib/api/schema";
import type { SalaryLaunch } from "./salary";

export type PaidMonth = components["schemas"]["PaidMonthData"];
export type PaidAtOldAmount = components["schemas"]["PaidAtOldAmountData"];

export type SalaryChange = {
  changedMonths: string[];
  paidAtOldAmount: PaidAtOldAmount | null;
};

export const NO_SALARY_CHANGE: SalaryChange = { changedMonths: [], paidAtOldAmount: null };

export function pendingAmountOf(launch: SalaryLaunch): number | null {
  return launch.pending_amount;
}

export function salaryChangeOf(
  employee: Pick<components["schemas"]["EmployeeData"], "amount_changed_months" | "paid_at_old_amount">,
): SalaryChange {
  const paid = employee.paid_at_old_amount;
  return {
    changedMonths: employee.amount_changed_months ?? [],
    paidAtOldAmount: paid && paid.months.length > 0 ? paid : null,
  };
}
