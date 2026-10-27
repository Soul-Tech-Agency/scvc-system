"use client";

import { useQuery } from "@tanstack/react-query";
import type { Ref } from "react";

import { HARVESTS_NO_PERMISSION } from "@/components/shared/harvest-select";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { NoPermissionText } from "@/components/shared/record-combobox";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { formatCount } from "@/lib/formatters";
import type { Harvest } from "@/lib/records/harvests";
import {
  PLANTING_PICKER_PAGE_SIZE,
  plantingListQueryOptions,
  plantingQueryOptions,
  type Planting,
} from "@/lib/records/plantings";
import { formatAreaAll } from "@/lib/units";

export const PLANTING_PLACEHOLDER = "Escolha o talhão";
export const PLANTING_SEARCH_LABEL = "Buscar talhão";
export const PLANTING_EMPTY_TEXT = "Nenhum talhão nesta safra.";
export const PLANTINGS_NO_PERMISSION = "Você não tem permissão para ver os talhões.";
export const PLANTING_CLEARED_TEXT = "Talhão limpo: a safra mudou.";
export const ADD_PLANTING_LABEL = "Adicionar plantio";

export function plantingCountText(count: number): string {
  return count === 1 ? "1 talhão" : `${formatCount(count)} talhões`;
}

export function plantingOptionLine(planting: Pick<Planting, "property_name" | "planted_area_m2">): string {
  const area = `${formatAreaAll(planting.planted_area_m2)} plantados`;
  return planting.property_name ? `${planting.property_name} · ${area}` : area;
}

export function pickHarvestInProgress(harvests: readonly Harvest[], today: string): Harvest | undefined {
  const byStart = [...harvests].sort((a, b) => b.starts_on.localeCompare(a.starts_on));
  return byStart.find((harvest) => harvest.starts_on <= today && today <= harvest.ends_on) ?? byStart[0];
}

export function PlantingCombobox({
  id,
  harvestId,
  value,
  onChange,
  variant,
  allLabel,
  clearLabel,
  onAddPlanting,
  disabled,
  className,
  ref,
  onBlur,
  ...aria
}: {
  id?: string;
  harvestId: string | null;
  value: string | null;
  onChange: (value: string | null, planting: Planting | null) => void;
  variant?: "field" | "filter";
  allLabel?: string;
  clearLabel?: string;
  onAddPlanting?: () => void;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
}) {
  const canRead = useCan("field:read");
  const canReadHarvests = useCan("harvest:read");
  const canCreate = useCan("field:create");
  const list = useQuery({
    ...plantingListQueryOptions({ harvest_id: harvestId ?? "", per_page: PLANTING_PICKER_PAGE_SIZE }),
    enabled: canRead && harvestId !== null,
  });
  const plantings = list.data?.data ?? [];
  const listed = plantings.find((planting) => planting.id === value);
  const detail = useQuery({
    ...plantingQueryOptions(value ?? ""),
    enabled: canRead && value !== null && !listed && (harvestId === null || !list.isPending),
  });

  if (!canRead) return <NoPermissionText id={id} text={PLANTINGS_NO_PERMISSION} />;
  if (!canReadHarvests) return <NoPermissionText id={id} text={HARVESTS_NO_PERMISSION} />;

  const options = plantings
    .filter((planting) => planting.deleted_at === null || planting.id === value)
    .map((planting) => ({
      value: planting.id,
      label: planting.field_name ?? "Talhão removido",
      description: plantingOptionLine(planting),
      keywords: planting.property_name ?? "",
    }));

  return (
    <OptionCombobox
      id={id}
      ref={ref}
      value={value}
      onChange={(next) => onChange(next, plantings.find((planting) => planting.id === next) ?? null)}
      options={options}
      variant={variant}
      allLabel={allLabel}
      clearLabel={clearLabel}
      emptyAction={
        onAddPlanting && canCreate ? (
          <Button type="button" variant="link" className="h-auto p-0 max-md:min-h-11" onClick={onAddPlanting}>
            {ADD_PLANTING_LABEL}
          </Button>
        ) : undefined
      }
      selectedLabel={listed?.field_name ?? detail.data?.field_name ?? null}
      selectedLoading={value !== null && (list.isLoading || detail.isLoading)}
      placeholder={PLANTING_PLACEHOLDER}
      label="Talhão"
      searchLabel={PLANTING_SEARCH_LABEL}
      emptyText={PLANTING_EMPTY_TEXT}
      countText={plantingCountText}
      isLoading={harvestId !== null && list.isPending}
      isError={list.isError}
      onRetry={() => void list.refetch()}
      disabled={disabled || harvestId === null}
      className={className}
      onBlur={onBlur}
      {...aria}
    />
  );
}
