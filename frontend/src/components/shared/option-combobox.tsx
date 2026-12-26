"use client";

import { useState, type ReactNode, type Ref } from "react";

import { AsyncCombobox, type ComboboxOption } from "@/components/shared/async-combobox";
import { narrowedTo, useFilterOnPaper } from "@/components/shared/filter-bar";
import { normalizeSearch } from "@/lib/normalize-search";

export { normalizeSearch };

export const ALL_OPTION_VALUE = "__todos__";

export function filterOptions<T extends { label: string; keywords?: string }>(
  options: readonly T[],
  search: string,
): readonly T[] {
  const query = normalizeSearch(search);
  return query
    ? options.filter((option) => normalizeSearch(`${option.label} ${option.keywords ?? ""}`).includes(query))
    : options;
}

export type OptionComboboxProps = {
  id?: string;
  value: string | null;
  onChange: (value: string | null) => void;
  options: readonly ComboboxOption[];
  variant?: "field" | "filter";
  label?: string;
  allLabel?: string;
  allOptionLabel?: string;
  selectedLabel?: string | null;
  selectedLoading?: boolean;
  placeholder?: string;
  searchLabel: string;
  emptyText: string;
  countText: (count: number) => string;
  footer?: ReactNode;
  emptyAction?: ReactNode;
  clearLabel?: string;
  isLoading?: boolean;
  isError?: boolean;
  onRetry?: () => void;
  onOpenChange?: (open: boolean) => void;
  onSearch?: (search: string) => void;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
};

export function OptionCombobox({
  id,
  value,
  onChange,
  options,
  variant = "field",
  label = "",
  allLabel = "",
  allOptionLabel = allLabel,
  selectedLabel = null,
  selectedLoading = false,
  placeholder = label,
  searchLabel,
  emptyText,
  countText,
  footer,
  emptyAction,
  clearLabel,
  isLoading,
  isError,
  onRetry,
  onOpenChange,
  onSearch,
  disabled,
  className,
  ref,
  onBlur,
  ...aria
}: OptionComboboxProps) {
  const [search, setSearch] = useState("");
  const isFilter = variant === "filter";
  const searching = normalizeSearch(search) !== "";
  const known = options.find((option) => option.value === value)?.label ?? selectedLabel;
  const waiting = value !== null && known === null && selectedLoading;
  const name = value === null ? null : (known ?? value);
  useFilterOnPaper(label ?? "", isFilter ? narrowedTo(name, allLabel ?? "") : null);
  const shown = waiting ? null : isFilter ? `${label}: ${name ?? allLabel}` : name;

  return (
    <AsyncCombobox
      id={id}
      ref={ref}
      value={value ?? (isFilter ? ALL_OPTION_VALUE : null)}
      selectedLabel={shown}
      selectedLoading={waiting}
      onChange={(option) =>
        onChange(option === null || option.value === ALL_OPTION_VALUE ? null : option.value)
      }
      options={onSearch ? options : filterOptions(options, search)}
      leadingOptions={
        isFilter && !searching ? [{ value: ALL_OPTION_VALUE, label: allOptionLabel }] : []
      }
      onSearchChange={(next) => {
        setSearch(next);
        onSearch?.(next);
      }}
      searchDelay={onSearch ? undefined : 0}
      onOpenChange={onOpenChange}
      isLoading={isLoading}
      isError={isError}
      onRetry={onRetry}
      placeholder={isFilter ? `${label}: ${allLabel}` : placeholder}
      searchLabel={searchLabel}
      sheetTitle={label || undefined}
      emptyText={emptyText}
      countText={countText}
      footer={footer}
      emptyAction={emptyAction}
      clearLabel={isFilter ? undefined : clearLabel}
      disabled={disabled}
      fit={isFilter}
      active={isFilter && value !== null}
      className={className}
      onBlur={onBlur}
      aria-label={isFilter ? (shown ?? label) : undefined}
      {...aria}
    />
  );
}
