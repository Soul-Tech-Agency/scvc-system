import type { PersonRef, Responsible } from "../api/people";

export function defaultResponsibles(caretakers: readonly Responsible[]): Responsible[] {
  return caretakers.filter((person) => !person.hidden && person.status === "active" && person.name !== null);
}

export function toRefs(people: readonly Pick<Responsible, "kind" | "id">[]): PersonRef[] {
  return people.map(({ kind, id }) => ({ kind, id }));
}
