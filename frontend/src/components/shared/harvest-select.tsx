"use client";

import { useQuery } from "@tanstack/react-query";
import { X } from "lucide-react";
import { useEffect, useImperativeHandle, useRef, type ComponentProps, type ReactNode, type Ref } from "react";

import { narrowedTo, useFilterOnPaper } from "@/components/shared/filter-bar";
import { NoPermissionText, type PickerOption } from "@/components/shared/record-combobox";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarPeriod } from "@/lib/formatters";
import {
  harvestListQueryOptions,
  harvestQueryOptions,
  type Harvest,
} from "@/lib/records/harvests";
import { cn } from "@/lib/utils";

export const HARVEST_PLACEHOLDER = "Escolha a safra";
export const HARVEST_EMPTY_TEXT = "Nenhuma safra encontrada.";
export const HARVESTS_NO_PERMISSION = "Você não tem permissão para ver as safras.";
export const HARVEST_LOAD_ERROR = "Não foi possível carregar. Tentar de novo.";
export const HARVEST_LOADING = "Carregando…";
export const WITHOUT_HARVEST_LABEL = "Sem safra";
export const LET_STOCK_CHOOSE_LABEL = "Deixar o estoque escolher";
export const HARVEST_PAGE_SIZE = 100;

const ALL_VALUE = "__todas__";
const RETRY_VALUE = "__tentar-de-novo__";
const SKELETON_OPTIONS = 3;

export const HARVEST_SEASON_LABELS: Readonly<Record<string, string>> = {
  first: "1ª safra",
  second: "2ª safra",
  third: "3ª safra",
};

export function harvestSeasonLabel(harvest: object): string | null {
  if (!("season" in harvest) || typeof harvest.season !== "string") return null;
  return Object.hasOwn(HARVEST_SEASON_LABELS, harvest.season)
    ? HARVEST_SEASON_LABELS[harvest.season]
    : null;
}

export function harvestOptionLine(harvest: Harvest): string {
  const period = formatCalendarPeriod(harvest.starts_on, harvest.ends_on);
  const season = harvestSeasonLabel(harvest);
  return season ? `${period} · ${season}` : period;
}

export type HarvestSelectProps = {
  id?: string;
  value: string | null;
  onChange: (value: string | null, harvest: Harvest | null) => void;
  onChooseAgain?: () => void;
  crop?: string | null;
  variant?: "field" | "filter";
  label?: string;
  allLabel?: string;
  allOptionLabel?: string;
  leadingOptions?: readonly PickerOption[];
  trailingOptions?: readonly PickerOption[];
  optionNote?: (value: string) => ReactNode;
  isOptionDisabled?: (value: string) => boolean;
  required?: boolean;
  pickDefault?: (harvests: readonly Harvest[]) => Harvest | undefined;
  placeholder?: string;
  clearLabel?: string;
  companyId?: string;
  disabled?: boolean;
  className?: string;
  active?: boolean;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
};

function OptionContent({
  label,
  details,
}: {
  label: string;
  details: readonly ReactNode[];
}) {
  return (
    <span className="flex min-w-0 flex-col items-start">
      <span>{label}</span>
      {details.map((detail, index) =>
        detail ? (
          <span key={index} className="text-muted-foreground">
            {detail}
          </span>
        ) : null,
      )}
    </span>
  );
}

export function HarvestSelect({
  id,
  value,
  onChange,
  onChooseAgain,
  crop,
  variant = "field",
  label,
  allLabel = "Todas",
  allOptionLabel,
  leadingOptions = [],
  trailingOptions = [],
  optionNote,
  isOptionDisabled,
  required = false,
  pickDefault,
  placeholder = HARVEST_PLACEHOLDER,
  clearLabel,
  companyId,
  disabled,
  className,
  active,
  ref,
  onBlur,
  ...aria
}: HarvestSelectProps) {
  const canRead = useCan("harvest:read");
  const scope = { companyId };
  const params = { per_page: HARVEST_PAGE_SIZE, ...(crop ? { crop } : {}) };
  const list = useQuery({ ...harvestListQueryOptions(params, scope), enabled: canRead });
  const harvests = list.data?.data ?? [];
  const special = [...leadingOptions, ...trailingOptions];
  const specialLabel = special.find((option) => option.value === value)?.label ?? null;
  const listed = value ? harvests.find((harvest) => harvest.id === value) : undefined;
  const detail = useQuery({
    ...harvestQueryOptions(value ?? "", scope),
    enabled:
      canRead && !required && value !== null && specialLabel === null && !listed && !list.isPending,
  });
  const choosable = isOptionDisabled ? harvests.filter((harvest) => !isOptionDisabled(harvest.id)) : harvests;
  const fallback =
    required && list.isSuccess && !listed ? (pickDefault?.(choosable) ?? choosable[0]) : undefined;
  const picked = useRef<string | null>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  useImperativeHandle(ref, () => trigger.current as HTMLButtonElement);

  useEffect(() => {
    if (!fallback || picked.current === fallback.id) return;
    picked.current = fallback.id;
    onChange(fallback.id, fallback);
  }, [fallback, onChange]);

  const isFilter = variant === "filter";
  const name = value === null ? null : (specialLabel ?? listed?.name ?? detail.data?.name ?? null);
  useFilterOnPaper(label ?? "", isFilter ? narrowedTo(value === null ? null : (name ?? ""), allLabel) : null);

  if (!canRead) return <NoPermissionText id={id} text={HARVESTS_NO_PERMISSION} />;

  const hasAll = !required && (isFilter || Boolean(allOptionLabel));
  const loadingName = value !== null && name === null && (list.isPending || detail.isPending);
  const shown = isFilter ? `${label ?? ""}: ${name ?? (value === null ? allLabel : "")}` : name;

  const change = (next: string) => {
    if (next === RETRY_VALUE) {
      void list.refetch();
      return;
    }
    if (next === ALL_VALUE) {
      onChange(null, null);
      return;
    }
    onChange(next, harvests.find((harvest) => harvest.id === next) ?? null);
  };

  const pressesOf = (
    option: string,
  ): Pick<ComponentProps<typeof SelectItem>, "onPointerUp" | "onClick"> =>
    !onChooseAgain || option !== value
      ? {}
      : {
          onPointerUp: (event) => {
            if (event.pointerType === "mouse" && !event.defaultPrevented) onChooseAgain();
          },
          onClick: onChooseAgain,
        };

  const specialItem = (option: PickerOption) => (
    <SelectItem key={option.value} value={option.value} textValue={option.label} {...pressesOf(option.value)}>
      <OptionContent
        label={option.label}
        details={[option.description, optionNote?.(option.value)]}
      />
    </SelectItem>
  );

  const clear =
    clearLabel && !isFilter && value !== null && !disabled ? (
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        aria-label={clearLabel}
        onClick={() => {
          trigger.current?.focus();
          onChange(null, null);
        }}
        className="absolute top-1/2 right-8 -translate-y-1/2 max-md:right-7 max-md:size-11"
      >
        <X aria-hidden="true" />
      </Button>
    ) : null;

  return (
    <div className={cn("relative w-full", isFilter && "md:w-auto", className)}>
      <Select
        value={value ?? (hasAll ? ALL_VALUE : "")}
        onValueChange={change}
        disabled={disabled}
        onOpenChange={(open) => {
          if (!open) onBlur?.();
        }}
      >
        <SelectTrigger
          id={id}
          ref={trigger}
          aria-label={isFilter ? shown ?? undefined : undefined}
          title={name ?? undefined}
          data-active={isFilter ? (active ?? value !== null) : undefined}
          className="w-full"
          {...aria}
        >
          <SelectValue placeholder={placeholder}>
            {loadingName ? (
              <span className="flex items-center">
                <span className="sr-only">{HARVEST_LOADING}</span>
                <span
                  data-slot="skeleton"
                  data-testid="harvest-selected-skeleton"
                  className="block h-4 w-32 max-w-full animate-pulse rounded-md bg-muted"
                />
              </span>
            ) : (
              <span className={cn("truncate", clear && "mr-10 md:mr-8")}>{shown ?? placeholder}</span>
            )}
          </SelectValue>
        </SelectTrigger>
        <SelectContent
          position="popper"
          align="start"
          aria-busy={list.isPending || undefined}
          onKeyDown={({ key, defaultPrevented, target }) => {
            const chose = key === "Enter" || (key === " " && defaultPrevented);
            if (chose && target instanceof HTMLElement && target.dataset.state === "checked") onChooseAgain?.();
          }}
        >
          {hasAll || leadingOptions.length > 0 ? (
            <SelectGroup>
              {hasAll ? (
                <SelectItem value={ALL_VALUE}>{allOptionLabel ?? allLabel}</SelectItem>
              ) : null}
              {leadingOptions.map(specialItem)}
            </SelectGroup>
          ) : null}
          <SelectGroup>
            {list.isPending ? (
              <div className="flex flex-col gap-1 p-1">
                <span className="sr-only">{HARVEST_LOADING}</span>
                {Array.from({ length: SKELETON_OPTIONS }, (_, index) => (
                  <Skeleton key={index} data-testid="harvest-skeleton" className="h-8" />
                ))}
              </div>
            ) : list.isError ? (
              <SelectItem value={RETRY_VALUE}>{HARVEST_LOAD_ERROR}</SelectItem>
            ) : harvests.length === 0 && special.length === 0 ? (
              <p className="px-2 py-1.5 text-sm text-muted-foreground">{HARVEST_EMPTY_TEXT}</p>
            ) : (
              harvests.map((harvest) => (
                <SelectItem
                  key={harvest.id}
                  value={harvest.id}
                  textValue={harvest.name}
                  disabled={isOptionDisabled?.(harvest.id)}
                  {...pressesOf(harvest.id)}
                >
                  <OptionContent
                    label={harvest.name}
                    details={[harvestOptionLine(harvest), optionNote?.(harvest.id)]}
                  />
                </SelectItem>
              ))
            )}
          </SelectGroup>
          {trailingOptions.length > 0 ? (
            <SelectGroup>{trailingOptions.map(specialItem)}</SelectGroup>
          ) : null}
        </SelectContent>
      </Select>
      {clear}
    </div>
  );
}
