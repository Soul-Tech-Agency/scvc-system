"use client";

import { SearchX, X } from "lucide-react";
import type { ReactNode } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL } from "@/components/shared/filter-bar";
import { Button } from "@/components/ui/button";

import { foundCountText, recordCountText } from "../lib/audit-labels";

export const FILTERED_EMPTY_TEXT =
  "Nenhum registro corresponde ao período e aos filtros escolhidos. Confira o período ou limpe os filtros.";

export function FilteredEmpty({ onClear }: { onClear: () => void }) {
  return (
    <EmptyState
      icon={SearchX}
      title="Nada encontrado"
      description={FILTERED_EMPTY_TEXT}
      action={
        <Button type="button" variant="outline" onClick={onClear}>
          {CLEAR_FILTERS_LABEL}
        </Button>
      }
    />
  );
}

export function RecordCount({ total, announce }: { total: number | undefined; announce: boolean }) {
  return (
    <>
      <span>{total === undefined ? null : recordCountText(total)}</span>
      <span aria-live="polite" className="sr-only">
        {announce && total !== undefined ? foundCountText(total) : ""}
      </span>
    </>
  );
}

export function FilterChip({
  children,
  removeLabel,
  onRemove,
}: {
  children: ReactNode;
  removeLabel: string;
  onRemove: () => void;
}) {
  return (
    <span className="inline-flex h-9 items-center gap-1 self-start rounded-md border pr-1 pl-3 text-sm max-md:h-11">
      {children}
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        aria-label={removeLabel}
        onClick={onRemove}
        className="max-md:size-11"
      >
        <X aria-hidden="true" />
      </Button>
    </span>
  );
}

export function openPeriod(container: HTMLElement | null): void {
  const target = Array.from(container?.querySelectorAll("button") ?? []).find((button) =>
    button.textContent?.startsWith("Período"),
  );
  const fallback = target ?? container?.querySelector<HTMLButtonElement>('button[aria-haspopup="dialog"]');
  fallback?.focus();
  fallback?.click();
}
