import { formatCalendarDate } from "@/lib/formatters";
import { isCalendarDate } from "@/lib/validators";

import type { Employee } from "../api/employees";
import { firstName, nameOf } from "./labels";
import { addDays } from "./time";

export const TERMINATION_TEXTS = {
  terminated: "Funcionário desligado.",
  ownerWarning: (name: string) =>
    `${name} está entre os donos da companhia e continua com o acesso depois do desligamento. O sistema nunca remove o acesso de um dono.`,
  ownerToast: (name: string) =>
    `Funcionário desligado. ${name} continua com o acesso, porque está entre os donos da companhia.`,
  accessKept: (name: string) =>
    `O acesso de ${name} à companhia continua, porque ele foi adicionado como membro depois dessa data. Para tirar o acesso, remova-o em Membros.`,
  accessEndsNow: (name: string) => `O acesso de ${name} à companhia termina assim que você desligar.`,
  accessEndsOn: (name: string, date: string) =>
    `O acesso de ${name} à companhia termina em ${date}, no dia seguinte ao último dia de trabalho.`,
  stillHasAccess: "Ele foi desligado e ainda tem acesso à companhia.",
  isOwner: "Ele é dono da companhia.",
  rehired: "Ele foi admitido de novo e continua com o acesso.",
  undo: "Ele volta a aparecer como Ativo.",
  undoWithoutAccess: (name: string) =>
    `Desfazer o desligamento não devolve o acesso. Para ${name} voltar a usar o sistema, adicione-o de novo como membro.`,
};

type Access = Pick<Employee, "partner_name" | "user_id" | "user_is_member" | "user_is_owner" | "user_member_since">;

export function hasAccess(employee: Access): boolean {
  return employee.user_id !== null && employee.user_is_member === true;
}

export function isLinkedOwner(employee: Access): boolean {
  return hasAccess(employee) && employee.user_is_owner === true;
}

function addedAfter(employee: Access, lastDay: string): boolean {
  return employee.user_member_since !== null && employee.user_member_since > lastDay;
}

export function accessLine(employee: Access, lastDay: string, today: string): string {
  if (!hasAccess(employee) || isLinkedOwner(employee) || !isCalendarDate(lastDay)) return "";
  const name = firstName(nameOf(employee));
  if (addedAfter(employee, lastDay)) return TERMINATION_TEXTS.accessKept(name);
  if (lastDay < today) return TERMINATION_TEXTS.accessEndsNow(name);
  const end = addDays(lastDay, 1);
  return isCalendarDate(end) ? TERMINATION_TEXTS.accessEndsOn(name, formatCalendarDate(end)) : "";
}

type Terminated = Access & Pick<Employee, "status" | "terminated_on" | "user_rehired">;

export function stillHasAccess(employee: Terminated): boolean {
  return employee.status === "terminated" && hasAccess(employee);
}

export function stillHasAccessText(employee: Terminated): string {
  if (isLinkedOwner(employee)) return `${TERMINATION_TEXTS.stillHasAccess} ${TERMINATION_TEXTS.isOwner}`;
  return employee.user_rehired === true ? TERMINATION_TEXTS.rehired : TERMINATION_TEXTS.stillHasAccess;
}

export function isRemovalPending(employee: Terminated): boolean {
  if (employee.terminated_on === null || !stillHasAccess(employee)) return false;
  return !isLinkedOwner(employee) && employee.user_rehired !== true && !addedAfter(employee, employee.terminated_on);
}

export function undoText(employee: Terminated): string {
  const lostAccess = employee.status === "terminated" && employee.user_id !== null && employee.user_is_member === false;
  return lostAccess
    ? `${TERMINATION_TEXTS.undo} ${TERMINATION_TEXTS.undoWithoutAccess(firstName(nameOf(employee)))}`
    : TERMINATION_TEXTS.undo;
}

export function terminatedToast(employee: Access): string {
  return isLinkedOwner(employee)
    ? TERMINATION_TEXTS.ownerToast(firstName(nameOf(employee)))
    : TERMINATION_TEXTS.terminated;
}
