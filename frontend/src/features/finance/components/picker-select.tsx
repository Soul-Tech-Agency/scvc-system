"use client";

import type { ReactNode, Ref } from "react";

import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectSeparator,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

export const PICKER_LOADING = "Carregando…";
export const PICKER_LOAD_ERROR = "Não foi possível carregar. Tentar de novo.";

const ALL_VALUE = "__todas__";
const RETRY_VALUE = "__tentar-de-novo__";
const ACTION_VALUE = "__acao__";
const SKELETON_OPTIONS = 3;

export type PickerItem = {
  value: string;
  label: string;
  details?: readonly ReactNode[];
  badge?: ReactNode;
  disabled?: boolean;
};

export type PickerGroup = { key: string; label: string | null; items: readonly PickerItem[] };

export type PickerAriaProps = {
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
};

export type PickerSelectProps = PickerAriaProps & {
  id?: string;
  value: string | null;
  onSelect: (value: string | null) => void;
  groups: readonly PickerGroup[];
  isPending: boolean;
  isError: boolean;
  onRetry: () => void;
  emptyText: string;
  variant: "field" | "filter";
  label?: string;
  allLabel?: string;
  allOptionLabel?: string;
  placeholder: string;
  selectedName: string | null;
  loadingName: boolean;
  action?: { label: string; onChoose: () => void } | null;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
};

function OptionContent({ item }: { item: PickerItem }) {
  return (
    <span className="flex min-w-0 flex-col items-start">
      <span className="flex flex-wrap items-center gap-2">
        <span>{item.label}</span>
        {item.badge}
      </span>
      {(item.details ?? []).map((detail, index) =>
        detail ? (
          <span key={index} className="text-muted-foreground">
            {detail}
          </span>
        ) : null,
      )}
    </span>
  );
}

export function PickerSelect({
  id,
  value,
  onSelect,
  groups,
  isPending,
  isError,
  onRetry,
  emptyText,
  variant,
  label,
  allLabel = "Todas",
  allOptionLabel,
  placeholder,
  selectedName,
  loadingName,
  action,
  disabled,
  className,
  ref,
  onBlur,
  ...aria
}: PickerSelectProps) {
  const isFilter = variant === "filter";
  const shown = isFilter
    ? `${label ?? ""}: ${selectedName ?? (value === null ? allLabel : "")}`
    : selectedName;
  const count = groups.reduce((sum, group) => sum + group.items.length, 0);

  const change = (next: string) => {
    if (next === RETRY_VALUE) {
      onRetry();
      return;
    }
    if (next === ACTION_VALUE) {
      action?.onChoose();
      return;
    }
    onSelect(next === ALL_VALUE ? null : next);
  };

  const options = isPending ? (
    <div className="flex flex-col gap-1 p-1">
      <span className="sr-only">{PICKER_LOADING}</span>
      {Array.from({ length: SKELETON_OPTIONS }, (_, index) => (
        <Skeleton key={index} data-testid="picker-skeleton" className="h-8" />
      ))}
    </div>
  ) : isError ? (
    <SelectItem value={RETRY_VALUE}>{PICKER_LOAD_ERROR}</SelectItem>
  ) : count === 0 ? (
    <p className="px-2 py-1.5 text-sm text-muted-foreground">{emptyText}</p>
  ) : (
    groups.map((group) =>
      group.items.length === 0 ? null : (
        <SelectGroup key={group.key}>
          {group.label ? <SelectLabel>{group.label}</SelectLabel> : null}
          {group.items.map((item) => (
            <SelectItem
              key={item.value}
              value={item.value}
              textValue={item.label}
              disabled={item.disabled}
            >
              <OptionContent item={item} />
            </SelectItem>
          ))}
        </SelectGroup>
      ),
    )
  );

  return (
    <div className={cn("relative w-full", isFilter && "md:w-auto", className)}>
      <Select
        value={value ?? (isFilter ? ALL_VALUE : "")}
        onValueChange={change}
        disabled={disabled}
        onOpenChange={(open) => {
          if (!open) onBlur?.();
        }}
      >
        <SelectTrigger
          id={id}
          ref={ref}
          aria-label={isFilter ? (shown ?? undefined) : undefined}
          title={selectedName ?? undefined}
          data-active={isFilter ? value !== null : undefined}
          className="w-full max-md:h-11"
          {...aria}
        >
          <SelectValue placeholder={placeholder}>
            {loadingName ? (
              <span className="flex items-center">
                <span className="sr-only">{PICKER_LOADING}</span>
                <span
                  data-slot="skeleton"
                  data-testid="picker-selected-skeleton"
                  className="block h-4 w-32 max-w-full animate-pulse rounded-md bg-muted"
                />
              </span>
            ) : (
              <span className="truncate">{shown ?? placeholder}</span>
            )}
          </SelectValue>
        </SelectTrigger>
        <SelectContent position="popper" align="start" aria-busy={isPending || undefined}>
          {isFilter ? (
            <SelectGroup>
              <SelectItem value={ALL_VALUE}>{allOptionLabel ?? allLabel}</SelectItem>
            </SelectGroup>
          ) : null}
          {options}
          {action && !isPending && !isError ? (
            <>
              <SelectSeparator />
              <SelectGroup>
                <SelectItem value={ACTION_VALUE} className="font-medium text-primary">
                  {action.label}
                </SelectItem>
              </SelectGroup>
            </>
          ) : null}
        </SelectContent>
      </Select>
    </div>
  );
}
