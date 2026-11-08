import type { PersonRef, Responsible } from "../api/people";

/**
 * The caretakers that come pre-marked in a finding's action (ADR 0021 AC-14): people who left (terminated
 * employees, removed members or employees) are skipped; a caretaker without access stays, marked.
 */
export function defaultResponsibles(caretakers: readonly Responsible[]): Responsible[] {
  return caretakers.filter((person) => !person.hidden && person.status === "active" && person.name !== null);
}

export function toRefs(people: readonly Pick<Responsible, "kind" | "id">[]): PersonRef[] {
  return people.map(({ kind, id }) => ({ kind, id }));
}
