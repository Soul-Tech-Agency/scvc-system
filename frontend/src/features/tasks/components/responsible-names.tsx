import { Fragment } from "react";

import { cn } from "@/lib/utils";

import type { Responsible } from "../api/people";
import { personLabel, personSpoken } from "../lib/person-label";

type Props = {
  people: readonly Responsible[];
  empty: string;
  className?: string;
};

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
