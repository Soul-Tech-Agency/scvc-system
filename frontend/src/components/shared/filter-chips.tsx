"use client";

import { X } from "lucide-react";
import { useLayoutEffect, useRef, type RefObject } from "react";

import { Button } from "@/components/ui/button";
import { focusPageHeading } from "@/lib/focus-page-heading";

export const ACTIVE_FILTERS_LABEL = "Filtros aplicados";
export const REMOVE_FILTER_SUFFIX = "(remover filtro)";

export type FilterChip = {
  key: string;
  label: string;
  value?: string;
  onRemove: () => void;
  show?: "always" | "desktop" | "phone";
};

export type FilterChipsProps = {
  chips: readonly FilterChip[];
  fallbackFocus?: RefObject<HTMLElement | null>;
};

export function FilterChips({ chips, fallbackFocus }: FilterChipsProps) {
  const buttons = useRef(new Map<string, HTMLButtonElement>());
  const pending = useRef<string | null | undefined>(undefined);
  const keys = chips.map((chip) => chip.key).join("|");

  useLayoutEffect(() => {
    if (pending.current === undefined) return;
    const target = pending.current;
    pending.current = undefined;
    const button = target === null ? null : buttons.current.get(target);
    const fallback = button ?? fallbackFocus?.current;
    if (fallback) fallback.focus();
    else focusPageHeading();
  }, [keys, fallbackFocus]);

  if (chips.length === 0) return null;

  const remove = (chip: FilterChip, index: number) => {
    pending.current = (chips[index + 1] ?? chips[index - 1])?.key ?? null;
    chip.onRemove();
  };

  return (
    <ul aria-label={ACTIVE_FILTERS_LABEL} className="flex min-w-0 flex-wrap items-center gap-2 max-md:shrink-0 max-md:flex-nowrap">
      {chips.map((chip, index) => {
        const text = chip.value === undefined ? chip.label : `${chip.label}: ${chip.value}`;
        return (
          <li key={chip.key} className="min-w-0 max-md:shrink-0">
            <Button
              ref={(node) => {
                if (node) buttons.current.set(chip.key, node);
                else buttons.current.delete(chip.key);
              }}
              type="button"
              variant="secondary"
              size="sm"
              className="rounded-full md:max-w-48 max-md:min-h-11 max-md:max-w-56"
              title={text}
              aria-label={`${text} ${REMOVE_FILTER_SUFFIX}`}
              onClick={() => remove(chip, index)}
            >
              <span className="truncate">{text}</span>
              <X aria-hidden="true" data-icon="inline-end" />
            </Button>
          </li>
        );
      })}
    </ul>
  );
}
