import { addMonths, formatYearMonth, isYearMonth, spokenMonth } from "@/lib/month";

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

export function staysOnSalary({ paid, month_closed: monthClosed }: { paid: boolean; month_closed?: boolean }): boolean {
  return paid || monthClosed === true;
}

export function needsSeveralSalaries(waiting: number, taken: readonly number[]): boolean {
  return waiting > Math.max(...taken);
}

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

export const SALARY_DEFAULT_MONTH_OFFSET = -1;

export function defaultReferenceMonth(kind: string | null, current: string): string {
  return kind === "salary" ? addMonths(current, SALARY_DEFAULT_MONTH_OFFSET) : current;
}

export function referenceMonthLabel(kind: string | null): string {
  return kind === "daily_wage" ? "Mês de referência" : "Mês de referência (mês trabalhado)";
}

export function referenceMonthEcho(kind: string | null, month: string): string | null {
  if (!kind || kind === "daily_wage" || !isYearMonth(month) || !isEmployeePaymentKind(kind)) return null;
  return `${TITLE_WORDS[kind]} de ${spokenMonth(month)}.`;
}

export function referenceMonthHelp(kind: string | null, current: string): string {
  if (kind === "daily_wage") return "O mês dos dias pagos. Dias de dois meses são dois pagamentos.";
  if (kind !== "salary") return "O mês a que o pagamento se refere, não o mês em que você paga.";
  const worked = addMonths(current, -1);
  const [workedName] = spokenMonth(worked).split(" de ");
  const [paidName] = spokenMonth(current).split(" de ");
  return `O mês trabalhado, não o mês em que você paga. O salário de ${workedName}, pago em ${paidName}, é ${formatYearMonth(worked)}.`;
}

function monthName(month: string): string {
  return spokenMonth(month).split(" de ")[0] ?? month;
}

export function salaryMonthCheckText(month: string, dateIso: string, paid: boolean): string | null {
  if (!isYearMonth(month) || dateIso.length < 7) return null;
  const dateMonth = dateIso.slice(0, 7);
  if (!isYearMonth(dateMonth) || month < dateMonth) return null;
  const noun = paid ? "a data do pagamento" : "o vencimento";
  const relation = month === dateMonth ? "também é em" : "é antes, em";
  return `Você informou o salário de ${spokenMonth(month)} e ${noun} ${relation} ${monthName(dateMonth)}. Se este pagamento é do mês trabalhado em ${monthName(addMonths(dateMonth, -1))}, corrija o mês de referência.`;
}
