import { addMonths } from "@/lib/month";

import type { EmployeeMonth } from "../api/employee-payments";
import { EMPLOYEE_PAYMENT_KINDS, halfDaysOf, type EmployeePaymentKind } from "./employee-payments";

export type SummaryCell = { amount: number; halfDays: number };

export type SummaryRow = { cells: SummaryCell[]; total: SummaryCell };

export type EmployeeSummary = SummaryRow & {
  employeeId: string;
  employeeName: string | null;
  kinds: (SummaryRow & { kind: EmployeePaymentKind })[];
};

export type PaymentSummary = {
  months: string[];
  employees: EmployeeSummary[];
  kinds: (SummaryRow & { kind: EmployeePaymentKind })[];
  monthTotals: SummaryRow;
};

export function monthsBetween(from: string, to: string): string[] {
  const months: string[] = [];
  for (let month = from; month <= to; month = addMonths(month, 1)) months.push(month);
  return months;
}

function emptyRow(size: number): SummaryRow {
  return {
    cells: Array.from({ length: size }, () => ({ amount: 0, halfDays: 0 })),
    total: { amount: 0, halfDays: 0 },
  };
}

function add(row: SummaryRow, index: number, amount: number, halfDays: number): void {
  const cell = row.cells[index];
  if (!cell) return;
  cell.amount += amount;
  cell.halfDays += halfDays;
  row.total.amount += amount;
  row.total.halfDays += halfDays;
}

function orderedKinds(rows: Map<EmployeePaymentKind, SummaryRow>) {
  return EMPLOYEE_PAYMENT_KINDS.flatMap((kind) => {
    const row = rows.get(kind);
    return row ? [{ kind, ...row }] : [];
  });
}

export function buildPaymentSummary(data: readonly EmployeeMonth[], from: string, to: string): PaymentSummary {
  const months = monthsBetween(from, to);
  const size = months.length;
  const employees = new Map<string, { row: SummaryRow; name: string | null; kinds: Map<EmployeePaymentKind, SummaryRow> }>();
  const kinds = new Map<EmployeePaymentKind, SummaryRow>();
  const monthTotals = emptyRow(size);

  for (const item of data) {
    const index = months.indexOf(item.month);
    if (index < 0) continue;
    const halfDays = halfDaysOf(item.days);
    let employee = employees.get(item.employee_id);
    if (!employee) {
      employee = { row: emptyRow(size), name: item.employee_name, kinds: new Map() };
      employees.set(item.employee_id, employee);
    }
    add(employee.row, index, item.total, halfDays);
    add(monthTotals, index, item.total, halfDays);
    for (const kind of EMPLOYEE_PAYMENT_KINDS) {
      const amount = item.by_kind[kind];
      if (!amount) continue;
      const kindDays = kind === "daily_wage" ? halfDays : 0;
      const own = employee.kinds.get(kind) ?? emptyRow(size);
      employee.kinds.set(kind, own);
      add(own, index, amount, kindDays);
      const all = kinds.get(kind) ?? emptyRow(size);
      kinds.set(kind, all);
      add(all, index, amount, kindDays);
    }
  }

  return {
    months,
    employees: [...employees.entries()].map(([employeeId, employee]) => ({
      employeeId,
      employeeName: employee.name,
      ...employee.row,
      kinds: orderedKinds(employee.kinds),
    })),
    kinds: orderedKinds(kinds),
    monthTotals,
  };
}
