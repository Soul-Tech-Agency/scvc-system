"use client";

import { ChevronDown, ChevronsUpDown, X } from "lucide-react";
import {
  useEffect,
  useEffectEvent,
  useImperativeHandle,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
  type Ref,
} from "react";

import { Button } from "@/components/ui/button";
import {
  Command,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet";
import { Skeleton } from "@/components/ui/skeleton";
import { OPTIONAL_MARK } from "@/components/shared/form-field";
import { SEARCH_DEBOUNCE_MS } from "@/components/shared/search-input";
import { useDebouncedCallback } from "@/lib/use-debounced-callback";
import { normalizeSearch } from "@/lib/normalize-search";
import { useMediaQuery } from "@/lib/use-media-query";
import { useSpendPressesOutside } from "@/lib/use-spend-presses-outside";
import { cn } from "@/lib/utils";

export const COMBOBOX_LOAD_ERROR = "Não foi possível carregar. Tentar de novo.";
export const COMBOBOX_MORE_RESULTS = "Digite para encontrar outros.";
export const COMBOBOX_LOAD_MORE = "Mostrar mais";
export const COMBOBOX_LOADING = "Carregando…";
export const COMBOBOX_SHEET_DESCRIPTION = "Digite para buscar e escolha uma opção.";

const SKELETON_OPTIONS = 3;

function fieldLabel(element: HTMLButtonElement | null): string | null {
  const text = element?.labels?.[0]?.textContent?.trim() ?? "";
  const label = text.endsWith(OPTIONAL_MARK) ? text.slice(0, -OPTIONAL_MARK.length).trim() : text;
  return label || null;
}
const RETRY_VALUE = "__tentar-de-novo__";

export type ComboboxOption = {
  value: string;
  label: string;
  adornment?: ReactNode;
  description?: ReactNode;
  keywords?: string;
  disabled?: boolean;
};

export type AsyncComboboxProps = {
  id?: string;
  value: string | null;
  selectedLabel: string | null;
  selectedAdornment?: ReactNode;
  selectedLoading?: boolean;
  onChange: (option: ComboboxOption | null) => void;
  options: readonly ComboboxOption[];
  leadingOptions?: readonly ComboboxOption[];
  trailingOptions?: readonly ComboboxOption[];
  onSearchChange: (search: string) => void;
  searchDelay?: number;
  onOpenChange?: (open: boolean) => void;
  isLoading?: boolean;
  isRefreshing?: boolean;
  isError?: boolean;
  onRetry?: () => void;
  hasMore?: boolean;
  onLoadMore?: () => void;
  loadMoreLabel?: string;
  placeholder: string;
  searchLabel: string;
  sheetTitle?: string;
  emptyText: string;
  emptyAction?: ReactNode;
  countText: (count: number) => string;
  footer?: ReactNode;
  clearLabel?: string;
  initialSearch?: string;
  isSelected?: (value: string) => boolean;
  closeOnSelect?: boolean;
  doneLabel?: string;
  disabled?: boolean;
  fit?: boolean;
  active?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-label"?: string;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
};

const NO_OPTIONS: readonly ComboboxOption[] = [];

export function AsyncCombobox({
  id,
  value,
  selectedLabel,
  selectedAdornment,
  selectedLoading = false,
  onChange,
  options,
  leadingOptions = NO_OPTIONS,
  trailingOptions = NO_OPTIONS,
  onSearchChange,
  searchDelay = SEARCH_DEBOUNCE_MS,
  onOpenChange,
  isLoading = false,
  isRefreshing = false,
  isError = false,
  onRetry,
  hasMore = false,
  onLoadMore,
  loadMoreLabel = COMBOBOX_LOAD_MORE,
  placeholder,
  searchLabel,
  sheetTitle,
  emptyText,
  emptyAction,
  countText,
  footer,
  clearLabel,
  initialSearch,
  isSelected,
  closeOnSelect = true,
  doneLabel,
  disabled,
  fit = false,
  active = false,
  className,
  ref,
  onBlur,
  ...aria
}: AsyncComboboxProps) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const trigger = useRef<HTMLButtonElement>(null);
  useImperativeHandle(ref, () => trigger.current as HTMLButtonElement, []);
  const [open, setOpen] = useState(false);
  const [title, setTitle] = useState(sheetTitle ?? placeholder);
  const [search, setSearch] = useState("");
  const [delivered, setDelivered] = useState("");
  const deliver = (text: string) => {
    setDelivered(text);
    onSearchChange(text);
  };
  const debounced = useDebouncedCallback(deliver, searchDelay);

  const [enterPending, setEnterPending] = useState(false);
  const enterHeld = useRef(false);
  const holdUntilSettled = (held: boolean) => {
    enterHeld.current = held;
    setEnterPending(held);
  };

  const changeSearch = (next: string) => {
    holdUntilSettled(false);
    setSearch(next);
    if (searchDelay > 0) {
      debounced.run(next);
      return;
    }
    debounced.cancel();
    deliver(next);
  };

  const changeOpen = (next: boolean) => {
    if (next) setTitle(sheetTitle ?? fieldLabel(trigger.current) ?? placeholder);
    if (next && initialSearch && search === "") {
      debounced.cancel();
      setSearch(initialSearch);
      deliver(initialSearch);
    }
    setOpen(next);
    onOpenChange?.(next);
    if (!next) {
      holdUntilSettled(false);
      debounced.cancel();
      if (search !== "" || delivered !== "") {
        setSearch("");
        deliver("");
      }
      onBlur?.();
    }
  };

  const { field, panel: list } = useSpendPressesOutside(open && isDesktop, () => changeOpen(false));

  const choose = (option: ComboboxOption) => {
    onChange(option);
    if (closeOnSelect) changeOpen(false);
  };
  const checked = (option: ComboboxOption) =>
    isSelected ? isSelected(option.value) : option.value === value;

  const query = normalizeSearch(search);
  const waiting = search !== delivered;
  const stale = waiting || isRefreshing;
  const listed = stale
    ? options.filter((option) => normalizeSearch(option.label).includes(query))
    : options;
  const loading = isLoading || (stale && listed.length === 0);
  const settled = !loading && !isError && !stale;
  const showEmpty = !loading && !isError && listed.length === 0;

  const firstChoice = [...leadingOptions, ...listed, ...trailingOptions].find(
    (option) => !option.disabled,
  );
  const applyPendingEnter = useEffectEvent(() => {
    enterHeld.current = false;
    if (firstChoice) choose(firstChoice);
    setEnterPending(false);
  });
  useEffect(() => {
    if (enterHeld.current && settled) applyPendingEnter();
  }, [settled]);

  useEffect(() => {
    if (isError && enterHeld.current) {
      enterHeld.current = false;
      setEnterPending(false);
    }
  }, [isError]);

  const holdEnter = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "Enter" || event.nativeEvent.isComposing || settled || isError) return;
    event.preventDefault();
    holdUntilSettled(true);
  };
  const keepFocusElsewhere = (event: Event) => {
    if (document.activeElement?.contains(trigger.current) === false) event.preventDefault();
  };
  const label = value !== null ? selectedLabel : null;
  const clearable = Boolean(clearLabel && label && !disabled);

  const triggerButton = (
    <Button
      ref={trigger}
      id={id}
      type="button"
      variant="outline"
      role="combobox"
      aria-expanded={open}
      aria-haspopup="listbox"
      disabled={disabled}
      title={label ?? undefined}
      {...aria}
      data-active={active}
      data-clearable={clearable || undefined}
      className={cn(
        "w-full min-w-0 justify-between font-normal",
        "h-11 border-input bg-transparent px-3 shadow-none md:h-10 dark:bg-input/30",
        "aria-invalid:border-destructive hover:bg-muted aria-expanded:bg-muted aria-expanded:text-foreground dark:hover:border-muted-foreground dark:hover:bg-input/30 dark:aria-expanded:bg-input/30",
        clearable && "pr-12",
      )}
    >
      {selectedLoading && !label ? (
        <span className="flex min-w-0 flex-1 items-center">
          <span className="sr-only">{COMBOBOX_LOADING}</span>
          <span
            data-slot="skeleton"
            data-testid="combobox-selected-skeleton"
            className="block h-4 w-32 max-w-full animate-pulse rounded-md bg-muted"
          />
        </span>
      ) : (
        <span className="flex min-w-0 flex-1 items-center gap-1">
          <span className={cn("min-w-0 truncate", !label && "text-muted-foreground")}>
            {label ?? placeholder}
          </span>
          {label ? selectedAdornment : null}
        </span>
      )}
      {fit ? (
        <ChevronDown aria-hidden="true" className="text-muted-foreground" />
      ) : (
        <ChevronsUpDown aria-hidden="true" className="text-muted-foreground" />
      )}
    </Button>
  );

  const optionItem = (option: ComboboxOption) => (
    <CommandItem
      key={option.value}
      value={option.value}
      disabled={option.disabled}
      data-checked={checked(option)}
      aria-checked={isSelected ? checked(option) : undefined}
      onSelect={() => choose(option)}
      className="items-start"
    >
      <span className="flex min-w-0 flex-col">
        <span className="flex min-w-0 items-center gap-1">
          <span className="truncate">{option.label}</span>
          {option.adornment}
        </span>
        {option.description ? (
          <span className="text-muted-foreground">{option.description}</span>
        ) : null}
      </span>
    </CommandItem>
  );

  const content = (
    <Command
      label={searchLabel}
      shouldFilter={false}
      onKeyDown={holdEnter}
      className="rounded-none bg-transparent p-0"
    >
      <CommandInput value={search} onValueChange={changeSearch} />
      <CommandList aria-busy={loading || stale || undefined} aria-multiselectable={isSelected ? true : undefined}>
        {leadingOptions.length > 0 ? (
          <CommandGroup>{leadingOptions.map(optionItem)}</CommandGroup>
        ) : null}
        {loading ? (
          <div className="flex flex-col gap-1 p-1">
            <span className="sr-only">{COMBOBOX_LOADING}</span>
            {Array.from({ length: SKELETON_OPTIONS }, (_, index) => (
              <Skeleton key={index} data-testid="combobox-skeleton" className="h-8" />
            ))}
          </div>
        ) : null}
        {isError && !loading ? (
          <CommandGroup>
            <CommandItem
              value={RETRY_VALUE}
              onSelect={() => {
                holdUntilSettled(false);
                onRetry?.();
              }}
            >
              {COMBOBOX_LOAD_ERROR}
            </CommandItem>
          </CommandGroup>
        ) : null}
        {!loading && !isError && listed.length > 0 ? (
          <CommandGroup>{listed.map(optionItem)}</CommandGroup>
        ) : null}
        {trailingOptions.length > 0 ? (
          <CommandGroup>{trailingOptions.map(optionItem)}</CommandGroup>
        ) : null}
      </CommandList>
      {showEmpty ? (
        <div className="flex flex-col items-start gap-2 px-3 py-4 text-sm">
          <p>{emptyText}</p>
          {emptyAction}
        </div>
      ) : null}
      {hasMore && settled && onLoadMore ? (
        <div className="px-2 py-1">
          <Button type="button" variant="ghost" size="sm" className="w-full max-md:h-11" onClick={onLoadMore}>
            {loadMoreLabel}
          </Button>
        </div>
      ) : hasMore && settled ? (
        <p className="px-3 py-2 text-sm text-muted-foreground">{COMBOBOX_MORE_RESULTS}</p>
      ) : null}
      {footer ? (
        <p data-slot="combobox-footer" className="px-3 py-2 text-sm text-muted-foreground">
          {footer}
        </p>
      ) : null}
      <p aria-live="polite" className="sr-only">
        {settled ? countText(listed.length) : enterPending && !isError ? COMBOBOX_LOADING : ""}
      </p>
    </Command>
  );

  const clear =
    clearable ? (
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        aria-label={clearLabel}
        onClick={() => {
          trigger.current?.focus();
          onChange(null);
        }}
        className="absolute top-1/2 right-8 -translate-y-1/2 max-md:size-11 max-md:right-7"
      >
        <X aria-hidden="true" />
      </Button>
    ) : null;

  if (!isDesktop) {
    return (
      <div className={cn("relative min-w-0", fit ? "w-full md:w-auto" : "w-full", className)}>
        <Sheet open={open} onOpenChange={changeOpen}>
          <SheetTrigger asChild>{triggerButton}</SheetTrigger>
          <SheetContent
            side="bottom"
            closesAtOnce
            onCloseAutoFocus={keepFocusElsewhere}
            className="max-h-svh"
          >
            <SheetHeader>
              <SheetTitle>{title}</SheetTitle>
              <SheetDescription className="sr-only">{COMBOBOX_SHEET_DESCRIPTION}</SheetDescription>
            </SheetHeader>
            <div className="px-4 pb-4">
              {content}
              {doneLabel ? (
                <Button type="button" className="mt-3 w-full" onClick={() => changeOpen(false)}>
                  {doneLabel}
                </Button>
              ) : null}
            </div>
          </SheetContent>
        </Sheet>
        {clear}
      </div>
    );
  }

  return (
    <div ref={field} className={cn("relative min-w-0", fit ? "w-full md:w-auto" : "w-full", className)}>
      <Popover open={open} onOpenChange={changeOpen}>
        <PopoverTrigger asChild>{triggerButton}</PopoverTrigger>
        <PopoverContent
          ref={list}
          aria-label={title}
          align="start"
          closesAtOnce
          onCloseAutoFocus={keepFocusElsewhere}
          className="w-(--radix-popover-trigger-width) min-w-72 p-1"
        >
          {content}
        </PopoverContent>
      </Popover>
      {clear}
    </div>
  );
}
