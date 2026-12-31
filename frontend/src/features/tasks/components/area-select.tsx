"use client";

import type { Ref } from "react";

import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

import { useAreas, useSectors, type Area, type Sector } from "../api/areas";
import { NO_AREA_FILTER, NO_AREA_LABEL } from "../lib/labels";

export const AREA_PLACEHOLDER = "Escolha a área";
export const NO_SECTOR_LABEL = "Sem setor";
export const ALL_AREAS = "Todas as áreas";
export const ALL_SECTORS = "Todos os setores";
export const NO_AREA_FOUND = "Nenhuma área encontrada.";
export const NO_SECTOR_FOUND = "Nenhum setor encontrado.";
export const LOAD_ERROR = "Não foi possível carregar. Tentar de novo.";
export const REMOVED_SUFFIX = "(removida)";
export const REMOVED_SECTOR_SUFFIX = "(removido)";

const NONE_VALUE = "__nenhum__";
const RETRY_VALUE = "__tentar__";

type Option = { id: string; name: string; removed: boolean; group?: string };

type CommonProps = {
  id?: string;
  value: string | null;
  onChange: (value: string | null) => void;
  variant?: "field" | "filter";
  current?: { id: string; name: string } | null;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
};

export function RecordSelect({
  id,
  value,
  onChange,
  variant = "field",
  current,
  disabled,
  className,
  ref,
  onBlur,
  options,
  pending,
  failed,
  onRetry,
  placeholder,
  noneLabel,
  emptyText,
  removedSuffix,
  filterName,
  noneShort,
  ...aria
}: CommonProps & {
  options: Option[];
  pending: boolean;
  failed: boolean;
  onRetry: () => void;
  placeholder: string;
  noneLabel?: string;
  emptyText: string;
  removedSuffix: string;
  filterName?: string;
  noneShort?: string;
}) {
  const label = (option: Option) => (option.removed ? `${option.name} ${removedSuffix}` : option.name);
  const listed = options.some((option) => option.id === value);
  const all =
    current && value === current.id && !listed ? [...options, { ...current, removed: true }] : options;
  const shown = all.find((option) => option.id === value);
  const visible = all.filter((option) => !option.removed || option.id === value || variant === "filter");
  const hasNone = noneLabel !== undefined;
  const closed = shown ? label(shown) : (noneShort ?? noneLabel ?? placeholder);
  const groups = visible.some((option) => option.group)
    ? [...new Set(visible.map((option) => option.group ?? ""))].map((name) => ({
        name,
        options: visible.filter((option) => (option.group ?? "") === name),
      }))
    : null;
  const item = (option: Option) => (
    <SelectItem key={option.id} value={option.id} textValue={label(option)}>
      {label(option)}
    </SelectItem>
  );
  return (
    <Select
      value={value ?? (hasNone ? NONE_VALUE : "")}
      disabled={disabled}
      onValueChange={(next) => {
        if (next === RETRY_VALUE) {
          onRetry();
          return;
        }
        onChange(next === NONE_VALUE ? null : next);
      }}
      onOpenChange={(open) => {
        if (!open) onBlur?.();
      }}
    >
      <SelectTrigger
        id={id}
        ref={ref}
        aria-label={filterName ? `${filterName}: ${closed}` : undefined}
        data-active={variant === "filter" ? value !== null : undefined}
        className={cn("w-full max-md:h-11", variant === "filter" && "md:w-auto", className)}
        {...aria}
      >
        <SelectValue placeholder={placeholder}>
          {filterName ? `${filterName}: ` : null}
          {closed}
        </SelectValue>
      </SelectTrigger>
      <SelectContent
        position="popper"
        align="start"
        aria-busy={pending || undefined}
        className="max-w-[calc(100vw-2rem)] md:max-w-md"
      >
        <SelectGroup>
          {hasNone ? <SelectItem value={NONE_VALUE}>{noneLabel}</SelectItem> : null}
          {pending ? (
            <div className="flex flex-col gap-1 p-1">
              {Array.from({ length: 3 }, (_, index) => (
                <Skeleton key={index} className="h-8" />
              ))}
            </div>
          ) : failed ? (
            <SelectItem value={RETRY_VALUE}>{LOAD_ERROR}</SelectItem>
          ) : visible.length === 0 ? (
            <p className="px-2 py-1.5 text-sm text-muted-foreground">{emptyText}</p>
          ) : groups ? null : (
            visible.map(item)
          )}
        </SelectGroup>
        {!pending && !failed && groups
          ? groups.map((group) => (
              <SelectGroup key={group.name}>
                <SelectLabel>{group.name}</SelectLabel>
                {group.options.map(item)}
              </SelectGroup>
            ))
          : null}
      </SelectContent>
    </Select>
  );
}

function toOption(record: Area | Sector): Option {
  return { id: record.id, name: record.name, removed: record.deleted_at !== null };
}

export function AreaSelect({ offersNoArea = false, ...props }: CommonProps & { offersNoArea?: boolean }) {
  const filter = props.variant === "filter";
  const areas = useAreas({ includeRemoved: filter });
  return (
    <RecordSelect
      {...props}
      options={[
        ...(areas.data?.data ?? []).map(toOption),
        ...(offersNoArea ? [{ id: NO_AREA_FILTER, name: NO_AREA_LABEL, removed: false }] : []),
      ]}
      pending={areas.isPending}
      failed={areas.isError}
      onRetry={() => void areas.refetch()}
      placeholder={AREA_PLACEHOLDER}
      noneLabel={filter ? ALL_AREAS : undefined}
      emptyText={NO_AREA_FOUND}
      removedSuffix={REMOVED_SUFFIX}
      filterName={filter ? "Área" : undefined}
      noneShort={filter ? "Todas" : undefined}
    />
  );
}

export function SectorSelect({ areaId, ...props }: CommonProps & { areaId: string | null }) {
  const filter = props.variant === "filter";
  const sectors = useSectors({
    ...(areaId ? { area_id: areaId } : {}),
    ...(filter ? { include_removed: true } : {}),
  });
  return (
    <RecordSelect
      {...props}
      disabled={props.disabled ?? (!filter && areaId === null)}
      options={(sectors.data?.data ?? []).map((sector) =>
        filter && areaId === null ? { ...toOption(sector), group: sector.area.name } : toOption(sector),
      )}
      pending={sectors.isPending}
      failed={sectors.isError}
      onRetry={() => void sectors.refetch()}
      placeholder={NO_SECTOR_LABEL}
      noneLabel={filter ? ALL_SECTORS : NO_SECTOR_LABEL}
      emptyText={NO_SECTOR_FOUND}
      removedSuffix={REMOVED_SECTOR_SUFFIX}
      filterName={filter ? "Setor" : undefined}
      noneShort={filter ? "Todos" : undefined}
    />
  );
}
