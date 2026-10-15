"use client";

import { ChevronsUpDown, X } from "lucide-react";
import { useImperativeHandle, useRef, useState, type ReactNode, type Ref } from "react";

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
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

export const COMBOBOX_LOAD_ERROR = "Não foi possível carregar. Tentar de novo.";
export const COMBOBOX_MORE_RESULTS = "Digite para encontrar outros.";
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
  description?: ReactNode;
  disabled?: boolean;
};

export type AsyncComboboxProps = {
  id?: string;
  value: string | null;
  selectedLabel: string | null;
  onChange: (option: ComboboxOption | null) => void;
  options: readonly ComboboxOption[];
  onSearchChange: (search: string) => void;
  isLoading?: boolean;
  isError?: boolean;
  onRetry?: () => void;
  hasMore?: boolean;
  placeholder: string;
  searchLabel: string;
  sheetTitle?: string;
  emptyText: string;
  emptyAction?: ReactNode;
  countText: (count: number) => string;
  clearLabel?: string;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
};

export function AsyncCombobox({
  id,
  value,
  selectedLabel,
  onChange,
  options,
  onSearchChange,
  isLoading = false,
  isError = false,
  onRetry,
  hasMore = false,
  placeholder,
  searchLabel,
  sheetTitle,
  emptyText,
  emptyAction,
  countText,
  clearLabel,
  disabled,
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
  const debounced = useDebouncedCallback(onSearchChange, SEARCH_DEBOUNCE_MS);

  const changeOpen = (next: boolean) => {
    if (next) setTitle(sheetTitle ?? fieldLabel(trigger.current) ?? placeholder);
    setOpen(next);
    if (!next) {
      debounced.cancel();
      if (search !== "") {
        setSearch("");
        onSearchChange("");
      }
      onBlur?.();
    }
  };

  const choose = (option: ComboboxOption) => {
    onChange(option);
    changeOpen(false);
  };

  const showEmpty = !isLoading && !isError && options.length === 0;
  const label = value !== null ? selectedLabel : null;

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
      className={cn(
        "w-full justify-between font-normal aria-invalid:border-destructive aria-expanded:bg-background aria-expanded:text-foreground dark:aria-expanded:bg-input/30",
        clearLabel && label && "pr-12",
      )}
    >
      <span className={cn("truncate", !label && "text-muted-foreground")}>
        {label ?? placeholder}
      </span>
      <ChevronsUpDown aria-hidden="true" className="text-muted-foreground" />
    </Button>
  );

  const content = (
    <Command label={searchLabel} shouldFilter={false} className="rounded-none bg-transparent p-0">
      <CommandInput
        value={search}
        onValueChange={(next) => {
          setSearch(next);
          debounced.run(next);
        }}
      />
      <CommandList aria-busy={isLoading || undefined}>
        {isLoading ? (
          <div className="flex flex-col gap-1 p-1">
            <span className="sr-only">{COMBOBOX_LOADING}</span>
            {Array.from({ length: SKELETON_OPTIONS }, (_, index) => (
              <Skeleton key={index} data-testid="combobox-skeleton" className="h-8" />
            ))}
          </div>
        ) : null}
        {isError && !isLoading ? (
          <CommandGroup>
            <CommandItem value={RETRY_VALUE} onSelect={() => onRetry?.()}>
              {COMBOBOX_LOAD_ERROR}
            </CommandItem>
          </CommandGroup>
        ) : null}
        {!isLoading && !isError && options.length > 0 ? (
          <CommandGroup>
            {options.map((option) => (
              <CommandItem
                key={option.value}
                value={option.value}
                disabled={option.disabled}
                data-checked={option.value === value}
                onSelect={() => choose(option)}
                className="items-start"
              >
                <span className="flex min-w-0 flex-col">
                  <span className="truncate">{option.label}</span>
                  {option.description ? (
                    <span className="text-muted-foreground">{option.description}</span>
                  ) : null}
                </span>
              </CommandItem>
            ))}
          </CommandGroup>
        ) : null}
      </CommandList>
      {showEmpty ? (
        <div className="flex flex-col items-start gap-2 px-3 py-4 text-sm">
          <p>{emptyText}</p>
          {emptyAction}
        </div>
      ) : null}
      {hasMore && !isLoading && !isError ? (
        <p className="px-3 py-2 text-sm text-muted-foreground">{COMBOBOX_MORE_RESULTS}</p>
      ) : null}
      <p aria-live="polite" className="sr-only">
        {!isLoading && !isError ? countText(options.length) : ""}
      </p>
    </Command>
  );

  const clear =
    clearLabel && label && !disabled ? (
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        aria-label={clearLabel}
        onClick={() => onChange(null)}
        className="absolute top-1/2 right-8 -translate-y-1/2 max-md:size-11 max-md:right-7"
      >
        <X aria-hidden="true" />
      </Button>
    ) : null;

  if (!isDesktop) {
    return (
      <div className={cn("relative w-full", className)}>
        <Sheet open={open} onOpenChange={changeOpen}>
          <SheetTrigger asChild>{triggerButton}</SheetTrigger>
          <SheetContent side="bottom" className="max-h-svh">
            <SheetHeader>
              <SheetTitle>{title}</SheetTitle>
              <SheetDescription className="sr-only">{COMBOBOX_SHEET_DESCRIPTION}</SheetDescription>
            </SheetHeader>
            <div className="px-4 pb-4">{content}</div>
          </SheetContent>
        </Sheet>
        {clear}
      </div>
    );
  }

  return (
    <div className={cn("relative w-full", className)}>
      <Popover open={open} onOpenChange={changeOpen}>
        <PopoverTrigger asChild>{triggerButton}</PopoverTrigger>
        <PopoverContent
          align="start"
          className="w-(--radix-popover-trigger-width) min-w-72 p-1"
        >
          {content}
        </PopoverContent>
      </Popover>
      {clear}
    </div>
  );
}
