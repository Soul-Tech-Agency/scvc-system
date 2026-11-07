import { FORMER_MEMBER_SUFFIX } from "./labels";
import type { Responsible } from "../api/people";

export const NO_ACCESS_MARK = "sem acesso";
export const NO_ACCESS_SUFFIX = `(${NO_ACCESS_MARK})`;
export const TERMINATED_SUFFIX = "(desligado)";
export const REMOVED_EMPLOYEE = "Funcionário removido";
/** An employee named by a link (`?responsavel=f.<id>`) who is no longer in the picker list: not current. */
export const NON_CURRENT_EMPLOYEE = `Funcionário ${TERMINATED_SUFFIX}`;
export const HIDDEN_EMPLOYEE = "Funcionário (oculto)";
export const REMOVED_PERSON = "pessoa removida";
export const NO_NAME_MARK = "—";

type Labelled = Pick<Responsible, "kind" | "name" | "status" | "access" | "hidden">;

export function personLabel(person: Labelled): string {
  if (person.kind === "employee") {
    if (person.hidden) return HIDDEN_EMPLOYEE;
    if (person.name === null) return REMOVED_EMPLOYEE;
    if (person.status === "terminated") return `${person.name} ${TERMINATED_SUFFIX}`;
    return person.access ? person.name : `${person.name} ${NO_ACCESS_SUFFIX}`;
  }
  if (person.name === null) return NO_NAME_MARK;
  return person.status === "removed" ? `${person.name} ${FORMER_MEMBER_SUFFIX}` : person.name;
}

export function personSpoken(person: Labelled): string {
  return person.kind === "member" && person.name === null ? REMOVED_PERSON : personLabel(person);
}

export function responsiblesText(people: readonly Labelled[]): string {
  return people.map(personLabel).join(", ");
}
