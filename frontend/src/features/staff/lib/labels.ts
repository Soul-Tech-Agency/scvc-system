import { formatCalendarDate, formatPhone } from "@/lib/formatters";

import type { Employee, EmploymentKind } from "../api/employees";

export const EMPLOYEES_PATH = "/funcionarios";
export const NEW_EMPLOYEE_PATH = "/funcionarios/novo";
export const DAY_PATH = "/ponto";
export const MY_TIME_PATH = "/meu-ponto";
export const HOME_PATH = "/inicio";
export const MEMBERS_PATH = "/membros";

export const REMOVED_PERSON = "Pessoa removida";
export const REFRESH_LABEL = "Atualizar";
export const RETRY_LABEL = "Tentar de novo";
export const READ_ONLY_TEXT = "Você pode ver estes dados, mas não pode alterá-los.";
export const NETWORK_TEXT = "Sem conexão com o servidor. Confira a internet e tente de novo.";

export const KIND_LABELS: Readonly<Record<EmploymentKind, string>> = {
  registered: "Registrado",
  contractor: "PJ",
  day_laborer: "Diarista",
};

export function employeeHref(id: string): string {
  return `${EMPLOYEES_PATH}/${id}`;
}

export function editEmployeeHref(id: string): string {
  return `${EMPLOYEES_PATH}/${id}/editar`;
}

export function employeeTimeHref(id: string, month?: string): string {
  return `${EMPLOYEES_PATH}/${id}/ponto${month ? `?mes=${month}` : ""}`;
}

export function printHref(id: string, month: string): string {
  return `${EMPLOYEES_PATH}/${id}/ponto/${month}/folha`;
}

export function paymentsHref(partnerId: string): string {
  return `/financeiro/pagamentos-a-funcionarios?funcionario=${partnerId}&periodo=todos`;
}

export function historyHref(id: string): string {
  return `/auditoria/alteracoes?entidade=employee&registro=${id}`;
}

export function nameOf(employee: Pick<Employee, "partner_name">): string {
  return employee.partner_name ?? REMOVED_PERSON;
}

export function isDayLaborer(employee: { kind: EmploymentKind }): boolean {
  return employee.kind === "day_laborer";
}

export function showsWithoutPunches(employee: Pick<Employee, "kind" | "expected_to_punch">): boolean {
  return employee.expected_to_punch ?? employee.kind === "registered";
}

export function startLabel(kind: EmploymentKind): string {
  return kind === "day_laborer" ? "Início" : "Admissão";
}

export function endLabel(kind: EmploymentKind): string {
  return kind === "day_laborer" ? "Fim" : "Desligamento";
}

export function startedText(employee: Pick<Employee, "kind" | "admitted_on">): string {
  const date = formatCalendarDate(employee.admitted_on);
  return employee.kind === "day_laborer" ? `início em ${date}` : `admitido em ${date}`;
}

export function lastDayText(employee: Pick<Employee, "kind" | "terminated_on">): string | null {
  if (!employee.terminated_on) return null;
  const date = formatCalendarDate(employee.terminated_on);
  return employee.kind === "day_laborer" ? `Fim: ${date}` : `Último dia: ${date}`;
}

export function isStillWorking(employee: Pick<Employee, "status" | "terminated_on">): boolean {
  return employee.status === "active" && employee.terminated_on !== null;
}

export function employeeCountText(total: number): string {
  return total === 1 ? "1 funcionário" : `${total} funcionários`;
}

export function dayCountText(days: number): string {
  return days === 1 ? "1 dia" : `${days} dias`;
}

export function firstName(name: string): string {
  return name.trim().split(/\s+/)[0] ?? name;
}

export function phoneText(phone: string | null | undefined): string {
  return formatPhone(phone).replaceAll(" ", "\u00a0");
}
