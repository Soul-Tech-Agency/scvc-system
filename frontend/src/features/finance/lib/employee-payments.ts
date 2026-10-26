import { formatYearMonth } from "@/lib/month";

export const EMPLOYEE_PAYMENT_KINDS = [
  "salary",
  "daily_wage",
  "advance",
  "overtime",
  "vacation",
  "thirteenth_salary",
  "termination",
  "bonus",
  "other",
] as const;

export type EmployeePaymentKind = (typeof EMPLOYEE_PAYMENT_KINDS)[number];

export const EMPLOYEE_PAYMENT_KIND_LABELS: Readonly<Record<EmployeePaymentKind, string>> = {
  salary: "Salário",
  daily_wage: "Diária",
  advance: "Adiantamento (vale)",
  overtime: "Hora extra",
  vacation: "Férias",
  thirteenth_salary: "13º salário",
  termination: "Rescisão",
  bonus: "Prêmio",
  other: "Outros",
};

const TITLE_WORDS: Readonly<Record<EmployeePaymentKind, string>> = {
  salary: "Salário",
  daily_wage: "Diárias",
  advance: "Adiantamento",
  overtime: "Hora extra",
  vacation: "Férias",
  thirteenth_salary: "13º salário",
  termination: "Rescisão",
  bonus: "Prêmio",
  other: "Pagamento",
};

export const REMOVED_EMPLOYEE_LABEL = "Funcionário removido";

export function isEmployeePaymentKind(value: unknown): value is EmployeePaymentKind {
  return EMPLOYEE_PAYMENT_KINDS.some((kind) => kind === value);
}

export function employeePaymentKindLabel(kind: string): string {
  return isEmployeePaymentKind(kind) ? EMPLOYEE_PAYMENT_KIND_LABELS[kind] : kind;
}

export function halfDaysOf(days: number): number {
  return Math.round(days * 2);
}

export function halfDaysText(halfDays: number): string {
  const whole = Math.floor(halfDays / 2);
  const number = halfDays % 2 === 0 ? String(whole) : `${whole},5`;
  return `${number} ${halfDays === 1 || halfDays === 2 ? "dia" : "dias"}`;
}

export function daysText(days: number): string {
  return halfDaysText(halfDaysOf(days));
}

export function perDayAmount(amount: number, halfDays: number): number | null {
  if (halfDays <= 0) return null;
  return Math.floor((4 * amount + halfDays) / (2 * halfDays));
}

export function paymentTitleDescription(kind: string, month: string, days: number | null): string {
  const word = isEmployeePaymentKind(kind) ? TITLE_WORDS[kind] : kind;
  const base = `${word} ${formatYearMonth(month)}`;
  return kind === "daily_wage" && days !== null ? `${base} (${daysText(days)})` : base;
}

export function paymentKindLine(kind: string, days: number | null): string {
  const label = employeePaymentKindLabel(kind);
  return kind === "daily_wage" && days !== null ? `${label} · ${daysText(days)}` : label;
}

export function employeePaymentCountText(count: number): string {
  return count === 1 ? "1 pagamento" : `${count} pagamentos`;
}
