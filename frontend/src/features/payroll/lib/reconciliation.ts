import type { components } from "@/lib/api/schema";
import type { AdvancePart, EmployeePayment } from "@/lib/records/employee-payments";

type Schemas = components["schemas"];
export type ReconciliationRow = Schemas["ReconciliationRowData"];
type SalaryLine = Schemas["SalaryLineData"];
type SalaryLineBody = Schemas["SetSalaryLinesBody"]["lines"][number];

export const NET_LINE_NAME = "Ajuste ao líquido do contador";

export type Situation = "matches" | "not_launched" | "paid" | "several" | "nothing_to_pay" | "differs";

export function situationOf(row: ReconciliationRow): Situation {
  if (row.net <= 0) return "nothing_to_pay";
  if (row.payments.length === 0) return "not_launched";
  if (row.difference === 0) return "matches";
  if (row.payments.some((payment) => payment.paid > 0)) return "paid";
  return row.payments.length > 1 ? "several" : "differs";
}

export function launchedOf(row: ReconciliationRow): number {
  return row.payments.reduce((total, payment) => total + payment.amount, 0);
}

export function paidOf(row: ReconciliationRow): number {
  return row.payments.reduce((total, payment) => total + payment.paid, 0);
}

export function advancesTakenFrom(row: ReconciliationRow, salaries: readonly EmployeePayment[]): AdvancePart[] {
  if (row.difference <= 0) return [];
  const ids = new Set(row.payments.map((payment) => payment.id));
  return salaries.filter((salary) => ids.has(salary.id)).flatMap((salary) => salary.advances_from_other_months ?? []);
}

export function sumOf(parts: readonly AdvancePart[]): number {
  return parts.reduce((total, part) => total + part.amount, 0);
}

function signed(line: Pick<SalaryLine, "kind" | "amount">): number {
  return line.kind === "deduct" ? -line.amount : line.amount;
}

export function linesForNet(lines: readonly SalaryLine[], amount: number, net: number): SalaryLineBody[] {
  const typed = lines.filter((line) => !line.repeating);
  const kept = typed.filter((line) => line.name !== NET_LINE_NAME);
  const before = typed.filter((line) => line.name === NET_LINE_NAME).reduce((total, line) => total + signed(line), 0);
  const adjustment = before + net - amount;
  return [
    ...kept.map(({ name, kind, amount: value, notes }) => ({ name, kind, amount: value, notes })),
    ...(adjustment === 0
      ? []
      : [{ name: NET_LINE_NAME, kind: adjustment > 0 ? "add" : "deduct", amount: Math.abs(adjustment), notes: null }]),
  ];
}
