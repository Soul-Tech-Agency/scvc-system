"use client";

import { useQuery } from "@tanstack/react-query";

import { FilterSelect } from "@/components/shared/filter-select";
import { HARVEST_PAGE_SIZE } from "@/components/shared/harvest-select";
import { pickHarvestInProgress } from "@/components/shared/planting-picker";
import { useCan } from "@/lib/account/active-company-context";
import { chipNameOf } from "@/lib/chip-name";
import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";
import { useHarvestFilter } from "@/lib/harvest-filter";
import { harvestListQueryOptions } from "@/lib/records/harvests";

import { useFieldOptions, usePropertyOptions } from "../api/fields";

export const ALL_HARVESTS = ALL_HARVESTS_PARAM;

export function PropertyFilter({ value, onChange }: { value: string | null; onChange: (value: string | null) => void }) {
  const canRead = useCan("field:read");
  const properties = usePropertyOptions(canRead);
  const options = (properties.data?.data ?? []).map((property) => ({ value: property.id, label: property.name }));
  if (options.length === 0) return null;
  return (
    <FilterSelect
      label="Propriedade"
      allLabel="Todas"
      allOptionLabel="Todas as propriedades"
      options={options}
      value={value}
      onChange={onChange}
    />
  );
}

export function useFieldChipName(id: string | null): string | null {
  const canRead = useCan("field:read");
  const fields = useFieldOptions(canRead && id !== null);
  return chipNameOf(id, canRead, false, {
    data: fields.data?.data.find((field) => field.id === id),
    isPending: fields.isPending,
  });
}

export function usePropertyChipName(id: string | null): string | null {
  const canRead = useCan("field:read");
  const properties = usePropertyOptions(canRead && id !== null);
  return chipNameOf(id, canRead, false, {
    data: properties.data?.data.find((property) => property.id === id),
    isPending: properties.isPending,
  });
}

export function useDefaultHarvest(today: string, param: string | null) {
  const canRead = useCan("harvest:read");
  const harvests = useQuery({ ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE }), enabled: canRead });
  const inProgress = harvests.isSuccess ? (pickHarvestInProgress(harvests.data.data, today)?.id ?? null) : null;
  const filter = useHarvestFilter(param, { fallback: inProgress });
  if (!canRead) return { ready: true, id: null };
  if (!harvests.isSuccess) return { ready: harvests.isError, id: harvests.isError ? filter.defaultId : null };
  return { ready: true, id: filter.defaultId };
}
