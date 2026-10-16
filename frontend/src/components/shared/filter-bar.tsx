"use client";

import { createContext, useContext, useRef, useState, type ReactNode } from "react";

import { Button } from "@/components/ui/button";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { useMediaQuery } from "@/lib/use-media-query";

export const CLEAR_FILTERS_LABEL = "Limpar filtros";
export const FILTERS_LABEL = "Filtros";
export const APPLY_LABEL = "Aplicar";
export const CLEAR_LABEL = "Limpar";
export const FILTERS_DESCRIPTION = "Escolha os filtros da lista.";

export const SHEET_FROM = 3;

const FilterSheetContext = createContext(false);

export function useInsideFilterSheet(): boolean {
  return useContext(FilterSheetContext);
}

export function filtersButtonText(activeCount: number): string {
  return activeCount > 0 ? `${FILTERS_LABEL} (${activeCount})` : FILTERS_LABEL;
}

export type FilterBarProps<TValues extends object> = {
  search?: ReactNode;
  values: TValues;
  onChange: (values: TValues) => void;
  renderFilters?: (
    values: TValues,
    change: (patch: Partial<TValues>) => void,
  ) => ReactNode;
  filterCount: number;
  activeCount: number;
  isFiltered: boolean;
  onClear: () => void;
  sheetFrom?: number;
};

export function FilterBar<TValues extends object>({
  search,
  values,
  onChange,
  renderFilters,
  filterCount,
  activeCount,
  isFiltered,
  onClear,
  sheetFrom = SHEET_FROM,
}: FilterBarProps<TValues>) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState(values);
  const filtersButton = useRef<HTMLButtonElement>(null);
  const inSheet = !isDesktop && filterCount >= sheetFrom && renderFilters;

  const clearButton = isFiltered ? (
    <Button type="button" variant="ghost" onClick={onClear} className="self-start md:self-auto">
      {CLEAR_FILTERS_LABEL}
    </Button>
  ) : null;

  if (inSheet) {
    const openSheet = () => {
      setDraft(values);
      setOpen(true);
    };
    return (
      <div className="flex flex-col gap-3">
        {search}
        <div className="flex flex-wrap items-center gap-2">
          <Button
            ref={filtersButton}
            type="button"
            variant="outline"
            aria-haspopup="dialog"
            aria-expanded={open}
            onClick={openSheet}
          >
            {filtersButtonText(activeCount)}
          </Button>
          {clearButton}
        </div>
        <Sheet open={open} onOpenChange={setOpen}>
          <SheetContent
            side="bottom"
            className="max-h-svh"
            onCloseAutoFocus={(event) => {
              if (!filtersButton.current) return;
              event.preventDefault();
              filtersButton.current.focus();
            }}
          >
            <SheetHeader>
              <SheetTitle>{FILTERS_LABEL}</SheetTitle>
              <SheetDescription className="sr-only">{FILTERS_DESCRIPTION}</SheetDescription>
            </SheetHeader>
            <FilterSheetContext.Provider value>
              <div className="flex flex-col gap-4 overflow-y-auto px-4">
                {renderFilters(draft, (patch) =>
                  setDraft((current) => ({ ...current, ...patch })),
                )}
              </div>
            </FilterSheetContext.Provider>
            <SheetFooter className="flex-row">
              <Button
                type="button"
                variant="outline"
                className="flex-1"
                onClick={() => {
                  onClear();
                  setOpen(false);
                }}
              >
                {CLEAR_LABEL}
              </Button>
              <Button
                type="button"
                className="flex-1"
                onClick={() => {
                  onChange(draft);
                  setOpen(false);
                }}
              >
                {APPLY_LABEL}
              </Button>
            </SheetFooter>
          </SheetContent>
        </Sheet>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-3 md:flex-row md:flex-wrap md:items-center">
      {search}
      {renderFilters?.(values, (patch) => onChange({ ...values, ...patch }))}
      {clearButton}
    </div>
  );
}
