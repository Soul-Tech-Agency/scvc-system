"use client";

import { SearchX } from "lucide-react";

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

export function openPeriod(container: HTMLElement | null): void {
  const target = Array.from(container?.querySelectorAll("button") ?? []).find((button) =>
    button.textContent?.startsWith("Período"),
  );
  const fallback = target ?? container?.querySelector<HTMLButtonElement>('button[aria-haspopup="dialog"]');
  fallback?.focus();
  fallback?.click();
}
