import { formatCalendarDate } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";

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

export function previewDatesText(months: readonly { due_on: string }[]): string {
  const dates = months.map((month) => formatCalendarDate(month.due_on));
  return dates.length <= 1 ? (dates[0] ?? "") : `${dates.slice(0, -1).join(", ")} e ${dates[dates.length - 1]}`;
}

export type LaunchSituation =
  | { kind: "pending" }
  | { kind: "failed"; message: string }
  | { kind: "open" }
  | { kind: "overdue" }
  | { kind: "partial" }
  | { kind: "paid" }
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
  return null;
}

export function situationOf(launch: SalaryLaunch, today: string): LaunchSituation {
  if (launch.status === "canceled" || launch.status === "canceling" || launch.payment_status === "canceled") {
    return { kind: "canceled", reason: cancelReasonText(launch), replacedByManual: launch.cancel_reason === "replaced_by_manual" };
  }
  if (launch.status === "pending") return { kind: "pending" };
  if (launch.status === "failed") {
    return { kind: "failed", message: launch.failure_message ?? "Não foi possível lançar este mês." };
  }
  if (launch.title_status === "settled") return { kind: "paid" };
  if (launch.title_status === "partial") return { kind: "partial" };
  return isLaunchOverdue(launch, today) ? { kind: "overdue" } : { kind: "open" };
}

function daysBetween(from: string, to: string): number {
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
