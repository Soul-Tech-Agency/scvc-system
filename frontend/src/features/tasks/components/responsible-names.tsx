import { Fragment } from "react";

import { cn } from "@/lib/utils";

import type { Responsible } from "../api/people";
import { personLabel, personSpoken } from "../lib/person-label";

type Props = {
  people: readonly Responsible[];
  /** Shown when the list is empty (the caller owns the wording). */
  empty: string;
  className?: string;
};

/**
 * Names of responsibles with their marks in the text (never color alone), wrapping at 360 px. Where the spoken
 * form differs from the written one (a purged member is written "—" and read "pessoa removida"), the screen
 * reader gets the spoken form and the dash is hidden from it.
 */
export function ResponsibleNames({ people, empty, className }: Props) {
  if (people.length === 0) return <span className={cn("text-muted-foreground", className)}>{empty}</span>;
  return (
    <span className={cn("break-words", className)}>
      {people.map((person, index) => {
        const written = personLabel(person);
        const spoken = personSpoken(person);
        const separator = index < people.length - 1 ? ", " : "";
        return (
          <Fragment key={`${person.kind}:${person.id || index}`}>
            {written === spoken ? (
              written
            ) : (
              <>
                <span aria-hidden="true">{written}</span>
                <span className="sr-only">{spoken}</span>
              </>
            )}
            {separator}
          </Fragment>
        );
      })}
    </span>
  );
}
