"use client";

import { FilteredEmpty as SharedFilteredEmpty } from "@/components/shared/list-parts";

import { foundCountText, recordCountText } from "../lib/audit-labels";

export const FILTERED_EMPTY_TEXT =
  "Nenhum registro corresponde ao período e aos filtros escolhidos. Confira o período ou limpe os filtros.";

export function FilteredEmpty({ onClear }: { onClear: () => void }) {
  return <SharedFilteredEmpty description={FILTERED_EMPTY_TEXT} onClear={onClear} />;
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
