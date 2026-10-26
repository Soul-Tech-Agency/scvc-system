"use client";

import type { Ref } from "react";

import { OptionCombobox } from "@/components/shared/option-combobox";
import { formatCount } from "@/lib/formatters";

import { useSectors, type Sector } from "../api/areas";
import { REMOVED_SECTOR_SUFFIX } from "./area-select";

export const SECTOR_PLACEHOLDER = "Escolha o setor";
export const SECTOR_SEARCH_LABEL = "Buscar setor";
export const SECTOR_EMPTY_TEXT = "Nenhum setor encontrado.";

export function sectorCountText(count: number): string {
  return count === 1 ? "1 setor" : `${formatCount(count)} setores`;
}

export function sectorLine(sector: Pick<Sector, "name" | "area">): string {
  return `${sector.name} · ${sector.area.name}`;
}

export function SectorCombobox({
  id,
  value,
  onChange,
  selectedLabel = null,
  includeRemoved = false,
  disabled,
  className,
  ref,
  onBlur,
  ...aria
}: {
  id?: string;
  value: string | null;
  onChange: (value: string | null, sector: Sector | null) => void;
  selectedLabel?: string | null;
  includeRemoved?: boolean;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
  "aria-required"?: boolean;
}) {
  const sectors = useSectors(includeRemoved ? { include_removed: true } : {});
  const list = [...(sectors.data?.data ?? [])].sort(
    (a, b) => a.area.name.localeCompare(b.area.name, "pt-BR") || a.name.localeCompare(b.name, "pt-BR"),
  );
  const options = list
    .filter((sector) => sector.deleted_at === null || includeRemoved || sector.id === value)
    .map((sector) => ({
      value: sector.id,
      label: sector.deleted_at === null ? sector.name : `${sector.name} ${REMOVED_SECTOR_SUFFIX}`,
      description: sector.area.name,
    }));
  return (
    <OptionCombobox
      id={id}
      ref={ref}
      value={value}
      onChange={(next) => onChange(next, list.find((sector) => sector.id === next) ?? null)}
      options={options}
      selectedLabel={selectedLabel}
      selectedLoading={sectors.isPending}
      placeholder={SECTOR_PLACEHOLDER}
      label="Setor"
      searchLabel={SECTOR_SEARCH_LABEL}
      emptyText={SECTOR_EMPTY_TEXT}
      countText={sectorCountText}
      isLoading={sectors.isPending}
      isError={sectors.isError}
      onRetry={() => void sectors.refetch()}
      disabled={disabled}
      className={className}
      onBlur={onBlur}
      {...aria}
    />
  );
}
