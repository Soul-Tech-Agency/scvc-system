import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import type { EmployeePayment } from "@/lib/records/employee-payments";

import type { Employee, EmploymentKind } from "../api/employees";
import type { SalaryLaunch } from "../api/salary";

export const NO_SALARY_TEXT =
  "Este funcionário ainda não tem salário. Informe o salário para que os meses passem a ser lançados em Contas a pagar. Nada é lançado antes disso.";
export const DIARISTA_ONLY_TEXT = "Para cadastrar um funcionário Registrado ou PJ, peça a quem tem acesso aos salários.";

export function hasFixedSalary(kind: EmploymentKind): boolean {
  return kind === "registered" || kind === "contractor";
}

export function salaryIsSet(employee: Pick<Employee, "salary">): boolean {
  return employee.salary !== null && employee.salary !== undefined;
}

export function dueRuleText(employee: Pick<Employee, "kind" | "pay_day">): string {
  return employee.kind === "contractor" && employee.pay_day
    ? `vence no dia ${employee.pay_day} de cada mês`
    : "vence no 5º dia útil de cada mês";
}

export function monthText(yearMonth: string): string {
  return formatYearMonth(yearMonth);
}

export function monthsListText(months: readonly string[]): string {
  const labels = months.map(monthText);
  return labels.length <= 1 ? (labels[0] ?? "") : `${labels.slice(0, -1).join(", ")} e ${labels[labels.length - 1]}`;
}

export function launchNoteText(months: readonly string[]): string {
  const turn = "A cada virada de mês, entra mais um.";
  if (months.length === 0) return `Nenhum salário entra em Contas a pagar ao cadastrar. ${turn}`;
  const names = months.map(monthText).join(" e o de ");
  return `Ao cadastrar, o salário de ${names} ${months.length === 1 ? "entra" : "entram"} em Contas a pagar. ${turn}`;
}

export function alreadyInFinanceText(months: readonly string[]): string {
  return `O salário de ${monthsListText(months)} não entra em Contas a pagar por este cadastro: já há salário desta pessoa nesse período no financeiro. Se este cadastro também tem valor a receber, registre em Pagamentos a funcionários, depois de pagar o outro.`;
}

export function previewDatesText(months: readonly { due_on: string }[]): string {
  const dates = months.map((month) => formatCalendarDate(month.due_on));
  return dates.length <= 1 ? (dates[0] ?? "") : `${dates.slice(0, -1).join(", ")} e ${dates[dates.length - 1]}`;
}

type ProportionalMonth = { reference_month: string; worked_days?: number | null };

function daysOfMonth(yearMonth: string): number {
  const [year, month] = yearMonth.split("-").map(Number);
  return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

export function workedDaysText(month: ProportionalMonth): string | null {
  return month.worked_days ? `${month.worked_days} de ${daysOfMonth(month.reference_month)} dias` : null;
}

export function proportionalSalary(salary: number, referenceMonth: string, workedDays: number): number {
  const days = daysOfMonth(referenceMonth);
  return Math.max(1, Math.floor((2 * salary * workedDays + days) / (2 * days)));
}

export function proportionalNoteText(months: readonly ProportionalMonth[], salary: number | null): string | null {
  const month = months.find((item) => item.worked_days);
  if (!month?.worked_days) return null;
  const text = `O salário de ${monthText(month.reference_month)}, mês da admissão, é proporcional a ${workedDaysText(month)}`;
  if (!salary || salary <= 0) return `${text}.`;
  const amount = proportionalSalary(salary, month.reference_month, month.worked_days);
  return `${text}: ${formatMoney(salary)} × ${month.worked_days} ÷ ${daysOfMonth(month.reference_month)} = ${formatMoney(amount)}.`;
}

export function editedText(launch: SalaryLaunch): string | null {
  const amount = launch.pending_amount ?? launch.amount;
  if (!launch.scheduled_amount || launch.scheduled_amount === amount) return null;
  const difference = amount - launch.scheduled_amount;
  return `Valor editado. Pelo salário: ${formatMoney(launch.scheduled_amount)} (${formatMoney(Math.abs(difference))} a ${difference > 0 ? "mais" : "menos"}).`;
}

export function salariesWithAdvance(payments: readonly EmployeePayment[]): Set<string> {
  return new Set(
    payments.flatMap((payment) => [
      ...(payment.advance_carry?.deductions ?? []).map((deduction) => deduction.salary_id),
      ...(payment.advances_from_other_months?.length ? [payment.id] : []),
    ]),
  );
}

export function amountCanChange(launch: SalaryLaunch): boolean {
  return (
    launch.status === "launched" &&
    launch.payment_status === "registered" &&
    launch.title_status === "open" &&
    launch.pending_amount === null
  );
}

export type LaunchSituation =
  | { kind: "pending" }
  | { kind: "waiting"; message: string }
  | { kind: "failed"; message: string }
  | { kind: "open" }
  | { kind: "overdue" }
  | { kind: "partial" }
  | { kind: "paid" }
  | { kind: "awaiting_reopen" }
  | { kind: "canceled"; reason: string | null; replacedByManual: boolean };

export function isLaunchOverdue(launch: SalaryLaunch, today: string): boolean {
  if (launch.title_overdue !== null) return launch.title_overdue;
  return (launch.open_amount ?? launch.amount) > 0 && (launch.title_next_due_on ?? launch.due_on) < today;
}

export const REPLACED_BY_MANUAL_TEXT = "Cancelada: substituída por um pagamento registrado à mão.";

function cancelReasonText(launch: SalaryLaunch): string | null {
  const settled = launch.status === "canceled" || launch.status === "canceling";
  if (launch.payment_status === "canceled" && !settled) return "Cancelada no pagamento";
  if (launch.cancel_reason === "replaced_by_manual") return REPLACED_BY_MANUAL_TEXT;
  if (launch.cancel_reason === "removed") return "Cancelada: funcionário removido";
  if (launch.cancel_reason === "terminated") return "Cancelada: funcionário desligado";
  if (launch.cancel_reason === "stopped") return "Cancelada: salário parado";
  return null;
}

export function situationOf(launch: SalaryLaunch, today: string): LaunchSituation {
  if (launch.status === "canceling" && launch.failure_code === "period_closed" && launch.payment_status !== "canceled") {
    return { kind: "awaiting_reopen" };
  }
  if (launch.status === "canceled" || launch.status === "canceling" || launch.payment_status === "canceled") {
    return { kind: "canceled", reason: cancelReasonText(launch), replacedByManual: launch.cancel_reason === "replaced_by_manual" };
  }
  if (launch.status === "pending") return { kind: "pending" };
  if (launch.status === "failed") {
    return {
      kind: launch.failure_code === "waiting_cancellation" ? "waiting" : "failed",
      message: launch.failure_message ?? "Não foi possível lançar este mês.",
    };
  }
  if (launch.title_status === "settled") return { kind: "paid" };
  if (launch.title_status === "partial") return { kind: "partial" };
  return isLaunchOverdue(launch, today) ? { kind: "overdue" } : { kind: "open" };
}

export function daysBetween(from: string, to: string): number {
  return Math.round((Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / 86_400_000);
}

export function overdueSummary(launches: readonly SalaryLaunch[], today: string): string | null {
  const overdue = launches
    .filter((launch) => situationOf(launch, today).kind === "overdue")
    .sort((a, b) => a.due_month.localeCompare(b.due_month));
  if (overdue.length === 0) return null;
  if (overdue.length > 1) return `${overdue.length} meses de salário vencidos.`;
  const launch = overdue[0];
  const days = daysBetween(launch.title_next_due_on ?? launch.due_on, today);
  const ago = days <= 0 ? "hoje" : days === 1 ? "há 1 dia" : `há ${days} dias`;
  return `Salário ${monthText(launch.reference_month)} vencido ${ago}.`;
}

export function orderLaunches(launches: readonly SalaryLaunch[]): SalaryLaunch[] {
  return [...launches].sort((a, b) => b.due_month.localeCompare(a.due_month));
}

export function paidNoteText(paidReferenceMonth: string): string {
  const [year, month] = paidReferenceMonth.split("-").map(Number);
  const next = month === 12 ? `${year + 1}-01` : `${year}-${String(month + 1).padStart(2, "0")}`;
  return `O salário de ${monthText(paidReferenceMonth)} já foi pago manualmente. Os lançamentos começam pelo de ${monthText(next)}.`;
}
