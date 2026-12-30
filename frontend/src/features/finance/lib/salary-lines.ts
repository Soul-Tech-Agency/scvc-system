import { formatMoney } from "@/lib/formatters";
import { formatPercent } from "@/lib/percent";

import type { EmployeePayment, RepeatingLine, RepeatingSalaryLines, SalaryLine } from "../api/employee-payments";

export const SALARY_LINE_KINDS = ["add", "deduct"] as const;
export type SalaryLineKind = (typeof SALARY_LINE_KINDS)[number];
export const SALARY_LINE_KIND_LABELS: Record<SalaryLineKind, string> = { add: "Soma", deduct: "Desconta" };

export function isSalaryLineKind(value: string): value is SalaryLineKind {
  return (SALARY_LINE_KINDS as readonly string[]).includes(value);
}

export function signedAmount(line: Pick<SalaryLine, "kind" | "amount">): number {
  return line.kind === "deduct" ? -line.amount : line.amount;
}

export function salaryLineLabel(line: SalaryLine, gross: number): string {
  const rate = line.rate === null ? "" : ` (${formatPercent(line.rate)} de ${formatMoney(gross)})`;
  return `${line.name}${rate}${line.notes ? ` (${line.notes})` : ""}`;
}

/** The lines that repeat in a month; both are `yyyy-mm`, which sorts as text. */
export function repeatingLinesOf(periods: RepeatingSalaryLines["periods"], month: string): RepeatingLine[] {
  const period = periods.filter((item) => item.first_month <= month).at(-1);
  return period?.lines.filter((line) => line.last_month === null || line.last_month >= month) ?? [];
}

export type SalaryParts = { gross: number; added: number; deducted: number; advances: number; net: number };

export function salaryParts(payment: Pick<EmployeePayment, "amount" | "gross_amount" | "salary_lines">): SalaryParts {
  const gross = payment.gross_amount ?? payment.amount;
  const sum = (kind: SalaryLineKind) =>
    payment.salary_lines.filter((line) => line.kind === kind).reduce((total, line) => total + line.amount, 0);
  const added = sum("add");
  const deducted = sum("deduct");
  return { gross, added, deducted, advances: gross + added - deducted - payment.amount, net: payment.amount };
}
