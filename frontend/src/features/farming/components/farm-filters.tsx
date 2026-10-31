"use client";

import { useQuery } from "@tanstack/react-query";

import { FilterSelect } from "@/components/shared/filter-select";
import { HARVEST_PAGE_SIZE } from "@/components/shared/harvest-select";
import { pickHarvestInProgress } from "@/components/shared/planting-picker";
import { useCan } from "@/lib/account/active-company-context";
import { harvestListQueryOptions } from "@/lib/records/harvests";

import { usePropertyOptions } from "../api/fields";

export const ALL_HARVESTS = "todas";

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

export function useDefaultHarvest(today: string) {
  const canRead = useCan("harvest:read");
  const harvests = useQuery({ ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE }), enabled: canRead });
  if (!canRead) return { ready: true, id: null };
  if (!harvests.isSuccess) return { ready: harvests.isError, id: null };
  return { ready: true, id: pickHarvestInProgress(harvests.data.data, today)?.id ?? null };
}
