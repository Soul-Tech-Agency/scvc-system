"use client";

import { IsRestoringProvider } from "@tanstack/react-query";
import { SlidersHorizontal } from "lucide-react";
import {
  createContext,
  useCallback,
  useContext,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";

import { FilterChips, type FilterChip } from "@/components/shared/filter-chips";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { useRememberedFilters } from "@/lib/remembered-filters";
import { useMediaQuery } from "@/lib/use-media-query";

export const CLEAR_FILTERS_LABEL = "Limpar filtros";
export const FILTERS_LABEL = "Filtros";
export const MORE_FILTERS_LABEL = "Mais filtros";
export const ACTIVE_FILTERS_SR = "filtros ativos";
export const ACTIVE_FILTER_SR = "filtro ativo";
export const MAIN_GROUP_LABEL = "Principais";
export const OTHER_GROUP_LABEL = "Outros";
export const BAR_LABEL = "Filtros da lista";
export const CLOSE_LABEL = "Fechar";
export const APPLY_LABEL = "Aplicar";
export const CLEAR_LABEL = "Limpar";
export const RESTORED_FILTERS_TEXT = "Filtros da sua última visita.";
export const FILTERS_DESCRIPTION = "Escolha os filtros da lista.";

export const SHEET_FROM = 3;
export const MAX_VISIBLE_FILTERS = 4;

export function needsMoreFilters(total: number, maxVisible: number = MAX_VISIBLE_FILTERS): boolean {
  return total > maxVisible;
}

export type FilterSurface = "desktop-bar" | "phone-bar" | "popover" | "sheet" | "paper";

type PaperFilter = { id: string; label: string; value: string | null };

type FilterBarContextValue = {
  surface: FilterSurface;
  registerInline: () => () => void;
  reportOnPaper: (filter: PaperFilter) => void;
};

const NO_REGISTRATION = () => () => undefined;
const NO_REPORT = () => undefined;
const EVERYTHING = /^(tod[oa]s?|tudo|qualquer)\b/i;
const ALL_OPTION = /^tod[oa]s$/i;

export const FilterBarContext = createContext<FilterBarContextValue>({
  surface: "desktop-bar",
  registerInline: NO_REGISTRATION,
  reportOnPaper: NO_REPORT,
});

export function narrowedTo(name: string | null, allLabel: string): string | null {
  if (name !== null) return ALL_OPTION.test(name) ? null : name;
  return EVERYTHING.test(allLabel) ? null : allLabel;
}

export function useFilterOnPaper(label: string, value: string | null) {
  const id = useId();
  const { surface, reportOnPaper } = useContext(FilterBarContext);
  const report = surface === "desktop-bar" || surface === "paper" ? reportOnPaper : NO_REPORT;

  useLayoutEffect(() => {
    report({ id, label, value });
  }, [report, id, label, value]);

  useLayoutEffect(() => () => report({ id, label: "", value: null }), [report, id]);
}

const FilterSheetContext = createContext(false);

export function useInsideFilterSheet(): boolean {
  return useContext(FilterSheetContext);
}

export function filtersButtonText(activeCount: number, label: string = FILTERS_LABEL): string {
  return activeCount > 0 ? `${label} (${activeCount})` : label;
}

function paperText(filters: readonly PaperFilter[], chips: readonly FilterChip[]): string | null {
  const chipValues = new Map(chips.map((chip) => [chip.label, chip.value]));
  const reported = filters.filter((filter) => filter.value !== null);
  const labels = new Set(reported.map((filter) => filter.label));
  const parts = [
    ...reported.map((filter) => `${filter.label} ${filter.value || (chipValues.get(filter.label) ?? "")}`.trim()),
    ...chips
      .filter((chip) => !labels.has(chip.label))
      .filter((chip) => !(chip.show === "phone" ? EVERYTHING : ALL_OPTION).test(chip.value ?? ""))
      .map((chip) => (chip.value === undefined ? chip.label : `${chip.label} ${chip.value}`)),
  ];
  return parts.length > 0 ? `${FILTERS_LABEL}: ${parts.join(", ")}` : null;
}

function withoutOwnLabel(chip: FilterChip): FilterChip {
  const prefix = `${chip.label}: `;
  return chip.value?.startsWith(prefix) ? { ...chip, value: chip.value.slice(prefix.length) } : chip;
}

function OffThePage({ children }: { children: ReactNode }) {
  const [host] = useState(() => document.createElement("div"));
  return createPortal(<IsRestoringProvider value>{children}</IsRestoringProvider>, host);
}

export type MoreFiltersMode = "immediate" | "confirm";

export type FilterBarProps<TValues extends object> = {
  search?: ReactNode;
  values: TValues;
  onChange: (values: TValues) => void;
  renderFilters?: (
    values: TValues,
    change: (patch: Partial<TValues>) => void,
  ) => ReactNode;
  renderMore?: (
    values: TValues,
    change: (patch: Partial<TValues>) => void,
  ) => ReactNode;
  moreActiveCount?: number;
  moreMode?: MoreFiltersMode;
  chips?: readonly FilterChip[];
  searchRef?: RefObject<HTMLElement | null>;
  filterCount: number;
  activeCount: number;
  sheetActiveCount?: number;
  isFiltered: boolean;
  onClear: () => void;
  sheetFrom?: number;
  canApply?: boolean;
  onApplyBlocked?: () => void;
  errorId?: string;
};

export function FilterBar<TValues extends object>({
  search,
  values,
  onChange,
  renderFilters,
  renderMore,
  moreActiveCount = 0,
  moreMode = "immediate",
  chips: givenChips = [],
  searchRef,
  filterCount,
  activeCount,
  sheetActiveCount,
  isFiltered,
  onClear,
  sheetFrom = SHEET_FROM,
  canApply = true,
  onApplyBlocked,
  errorId,
}: FilterBarProps<TValues>) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const { restored } = useRememberedFilters();
  const surfaceKey = isDesktop ? "desktop" : "phone";
  const [openOn, setOpenOn] = useState<string | null>(null);
  const open = openOn === surfaceKey;
  const setOpen = (next: boolean) => setOpenOn(next ? surfaceKey : null);
  const [keptFor, setKeptFor] = useState<string | null>(null);
  const [draft, setDraft] = useState(values);
  const [inlineCount, setInlineCount] = useState(0);
  const moreButton = useRef<HTMLButtonElement>(null);
  const group = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const hasMore = renderMore !== undefined;
  const inSheet = !isDesktop && renderFilters && (hasMore || filterCount >= sheetFrom);

  const registerInline = useCallback(() => {
    setInlineCount((count) => count + 1);
    return () => setInlineCount((count) => count - 1);
  }, []);

  const [onPaper, setOnPaper] = useState<readonly PaperFilter[]>([]);
  const reportOnPaper = useCallback((filter: PaperFilter) => {
    setOnPaper((current) => {
      const known = current.find((each) => each.id === filter.id);
      if (!known) return filter.value === null ? current : [...current, filter];
      if (known.label === filter.label && known.value === filter.value) return current;
      return current.map((each) => (each.id === filter.id ? filter : each));
    });
  }, []);

  const handleClear = () => {
    const target =
      searchRef?.current ??
      group.current?.querySelector<HTMLElement>('[role="search"] input') ??
      moreButton.current ??
      group.current?.querySelector<HTMLElement>('button[role="combobox"], [role="combobox"], input');
    setKeptFor(null);
    onClear();
    target?.focus();
  };

  const clearButton = isFiltered ? (
    <Button type="button" variant="ghost" size={isDesktop ? "sm" : "default"} onClick={handleClear} className="shrink-0 max-md:h-11">
      {CLEAR_FILTERS_LABEL}
    </Button>
  ) : null;

  const chips = givenChips.map(withoutOwnLabel);
  const shownChips = chips.filter((chip) => chip.show === "always" || chip.show === undefined || (chip.show === "desktop") === isDesktop);
  const chipRow = <FilterChips chips={shownChips} fallbackFocus={moreButton} />;
  const appliedLine = (
    <div className="flex flex-col gap-2 has-[>div:empty]:hidden md:flex-row md:items-start">
      <div className="flex min-w-0 items-center gap-2 max-md:overflow-x-auto md:items-start">
        {chipRow}
        {clearButton}
      </div>
      {restored && isFiltered ? (
        <p className="shrink-0 text-sm text-muted-foreground md:leading-8">{RESTORED_FILTERS_TEXT}</p>
      ) : null}
    </div>
  );

  const wrap = (surface: FilterSurface, content: ReactNode) => (
    <FilterBarContext.Provider value={{ surface, registerInline, reportOnPaper }}>{content}</FilterBarContext.Provider>
  );
  const paperLine = paperText(onPaper, chips);
  const paper = paperLine ? (
    <p
      data-slot="filters-on-paper"
      data-text={paperLine}
      className="hidden text-sm wrap-anywhere before:content-[attr(data-text)] print:block"
    />
  ) : null;

  if (inSheet) {
    const openSheet = () => {
      setDraft(values);
      setKeptFor(null);
      setOpen(true);
    };
    const changeDraft = (patch: Partial<TValues>) => setDraft((current) => ({ ...current, ...patch }));
    const sheetCount = sheetActiveCount ?? activeCount;
    const buttonLabel = inlineCount > 0 ? MORE_FILTERS_LABEL : FILTERS_LABEL;
    return (
      <>
        {paper}
        <div
          ref={group}
          role="group"
          aria-label={BAR_LABEL}
          data-filtered={isFiltered || undefined}
          className="filter-pills flex flex-col gap-2 print:hidden"
        >
          <div className="flex items-center gap-2">
            {search ? <div className="min-w-0 flex-1">{wrap("desktop-bar", search)}</div> : null}
            <Button
              ref={moreButton}
              type="button"
              variant="outline"
              aria-haspopup="dialog"
              aria-expanded={open}
              aria-invalid={errorId ? true : undefined}
              aria-describedby={errorId}
              onClick={openSheet}
            >
              <SlidersHorizontal aria-hidden="true" data-icon="inline-start" />
              {filtersButtonText(sheetCount, buttonLabel)}
            </Button>
          </div>

          {hasMore ? (
            <div className="-m-2 flex items-center gap-2 overflow-x-auto p-2 empty:hidden">
              {wrap("phone-bar", renderFilters(values, (patch) => onChange({ ...values, ...patch })))}
            </div>
          ) : null}

          {appliedLine}

          <Sheet open={open} onOpenChange={setOpen}>
            <SheetContent
              side="bottom"
              className="max-h-svh"
              onCloseAutoFocus={(event) => {
                if (!moreButton.current) return;
                event.preventDefault();
                moreButton.current.focus();
              }}
            >
              <SheetHeader>
                <SheetTitle>{FILTERS_LABEL}</SheetTitle>
                <SheetDescription className="sr-only">{FILTERS_DESCRIPTION}</SheetDescription>
              </SheetHeader>
              <FilterSheetContext.Provider value>
                <div className="flex flex-col gap-4 overflow-y-auto px-4 pb-1">
                  {hasMore ? (
                    <>
                      <section
                        aria-labelledby={`${titleId}-main`}
                        className="hidden flex-col gap-3 has-[[data-slot=filter-field]]:flex"
                      >
                        <h3 id={`${titleId}-main`} className="text-sm font-medium">
                          {MAIN_GROUP_LABEL}
                        </h3>
                        {wrap("sheet", renderFilters(draft, changeDraft))}
                      </section>
                      <section aria-labelledby={`${titleId}-other`} className="flex flex-col gap-3">
                        <h3 id={`${titleId}-other`} className="text-sm font-medium">
                          {OTHER_GROUP_LABEL}
                        </h3>
                        {wrap("sheet", renderMore(draft, changeDraft))}
                      </section>
                    </>
                  ) : (
                    renderFilters(draft, changeDraft)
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
                    if (!canApply) {
                      onApplyBlocked?.();
                      return;
                    }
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
        <OffThePage>{wrap("paper", renderFilters(values, () => undefined))}</OffThePage>
      </>
    );
  }

  const confirm = moreMode === "confirm";
  const moreValues = confirm ? draft : values;
  const changeMore = (patch: Partial<TValues>) => {
    if (confirm) {
      setDraft((current) => ({ ...current, ...patch }));
      setKeptFor(JSON.stringify(values));
    }
    else onChange({ ...values, ...patch });
  };
  const changeOpen = (next: boolean) => {
    if (next && keptFor !== JSON.stringify(values)) setDraft(values);
    setOpen(next);
  };

  const moreTrigger = hasMore ? (
    <Popover open={open} onOpenChange={changeOpen}>
      <PopoverTrigger asChild>
        <Button
          ref={moreButton}
          type="button"
          variant="outline"
          aria-haspopup="dialog"
          aria-expanded={open}
        >
          <SlidersHorizontal aria-hidden="true" data-icon="inline-start" />
          {MORE_FILTERS_LABEL}
          {moreActiveCount > 0 ? (
            <>
              {" "}
              <Badge variant="secondary">{moreActiveCount}</Badge>
              {" "}
              <span className="sr-only">
                {moreActiveCount === 1 ? ACTIVE_FILTER_SR : ACTIVE_FILTERS_SR}
              </span>
            </>
          ) : null}
        </Button>
      </PopoverTrigger>
      <PopoverContent
        align="start"
        aria-labelledby={titleId}
        className="max-h-(--radix-popover-content-available-height) w-[min(36rem,calc(100vw-2rem))] overflow-y-auto"
      >
        <h2 id={titleId} className="text-sm font-medium">
          {MORE_FILTERS_LABEL}
        </h2>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          {wrap("popover", renderMore(moreValues, changeMore))}
        </div>
        <div className="flex justify-end gap-2">
          {confirm ? (
            <Button
              type="button"
              onClick={() => {
                if (!canApply) {
                  onApplyBlocked?.();
                  return;
                }
                onChange(draft);
                setKeptFor(null);
                setOpen(false);
              }}
            >
              {APPLY_LABEL}
            </Button>
          ) : null}
          <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
            {CLOSE_LABEL}
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  ) : null;

  return (
    <>
      {paper}
      <div
        ref={group}
        role="group"
        aria-label={BAR_LABEL}
        data-filtered={isFiltered || undefined}
        className="filter-pills flex flex-col gap-2 print:hidden"
      >
        <div className="flex flex-col gap-3 md:flex-row md:flex-wrap md:items-center md:gap-2">
          {wrap("desktop-bar", search)}

          {wrap(
            "desktop-bar",
            renderFilters?.(values, (patch) => onChange({ ...values, ...patch })),
          )}

          {moreTrigger}
        </div>

        {appliedLine}
      </div>
    </>
  );
}
