import { cn } from "@/lib/utils";

import type { Responsible } from "../api/people";
import { personLabel, personSpoken } from "../lib/person-label";

type Props = {
  people: readonly Responsible[];
  /** Shown when the list is empty (the caller owns the wording). */
  empty: string;
  className?: string;
};

/** Names of responsibles with their marks in the text (never color alone), wrapping at 360 px. */
export function ResponsibleNames({ people, empty, className }: Props) {
  if (people.length === 0) return <span className={cn("text-muted-foreground", className)}>{empty}</span>;
  return (
    <span className={cn("break-words", className)}>
      {people.map((person, index) => (
        <span key={`${person.kind}:${person.id || index}`} aria-label={personSpoken(person)}>
          {personLabel(person)}
          {index < people.length - 1 ? ", " : ""}
        </span>
      ))}
    </span>
  );
}
