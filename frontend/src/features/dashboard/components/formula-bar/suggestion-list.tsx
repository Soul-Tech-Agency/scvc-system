import { useEffect, useRef } from "react";

import { cn } from "@/lib/utils";

import type { Suggestion } from "../../lib/formula-text/suggestions";

export function optionId(listId: string, index: number): string {
  return `${listId}-${index}`;
}

export function SuggestionList({
  id,
  label,
  emptyText,
  options,
  active,
  onPick,
}: {
  id: string;
  label: string;
  emptyText: string;
  options: readonly Suggestion[];
  active: number;
  onPick: (option: Suggestion) => void;
}) {
  const list = useRef<HTMLUListElement>(null);
  useEffect(() => {
    list.current?.children[active]?.scrollIntoView({ block: "nearest" });
  }, [active, options]);

  return (
    <div
      className="absolute inset-x-0 top-full z-50 mt-1 rounded-lg bg-popover p-1 text-sm text-popover-foreground shadow-md ring-1 ring-foreground/10"
      onMouseDown={(event) => event.preventDefault()}
    >
      <p aria-hidden="true" className="px-2 py-1.5 text-muted-foreground">
        {label}
      </p>
      {options.length === 0 ? <p className="px-2 py-1.5">{emptyText}</p> : null}
      <ul ref={list} id={id} role="listbox" aria-label={label} className="max-h-64 overflow-y-auto">
        {options.map((option, index) => (
          <li
            key={option.id}
            id={optionId(id, index)}
            role="option"
            aria-selected={index === active}
            aria-posinset={index + 1}
            aria-setsize={options.length}
            className={cn(
              "flex cursor-default flex-wrap items-center justify-between gap-x-4 rounded-md px-2 py-1.5 max-md:min-h-11",
              index === active ? "bg-accent text-accent-foreground" : "hover:bg-accent/50",
            )}
            onClick={() => onPick(option)}
          >
            <span className="min-w-0 wrap-anywhere">{option.label}</span>{" "}
            {option.detail ? <span className="text-muted-foreground">{option.detail}</span> : null}
          </li>
        ))}
      </ul>
    </div>
  );
}
