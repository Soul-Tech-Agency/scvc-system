import { useQuery } from "@tanstack/react-query";

import type { FilterChip } from "@/components/shared/filter-chips";
import { CHIP_NAME_LOADING, CHIP_NAME_UNKNOWN } from "@/lib/chip-name";

import { AREAS_PAGE_SIZE, SECTORS_PAGE_SIZE, areaListQueryOptions, sectorListQueryOptions } from "../api/areas";

export function useAreaChips(
  filters: { area: string | null; setor: string | null },
  setFilters: (patch: { area?: null; setor?: null }) => void,
): FilterChip[] {
  const areas = useQuery({
    ...areaListQueryOptions({ per_page: AREAS_PAGE_SIZE, include_removed: true }),
    enabled: filters.area !== null,
  });
  const sectors = useQuery({
    ...sectorListQueryOptions({ per_page: SECTORS_PAGE_SIZE, include_removed: true }),
    enabled: filters.setor !== null,
  });
  const chips: FilterChip[] = [];
  if (filters.area) {
    const name = areas.data?.data.find((area) => area.id === filters.area)?.name;
    chips.push({
      key: "area",
      label: "Área",
      value: name ?? (areas.isPending ? CHIP_NAME_LOADING : CHIP_NAME_UNKNOWN),
      onRemove: () => setFilters({ area: null, setor: null }),
    });
  }
  if (filters.setor) {
    const name = sectors.data?.data.find((sector) => sector.id === filters.setor)?.name;
    chips.push({
      key: "setor",
      label: "Setor",
      value: name ?? (sectors.isPending ? CHIP_NAME_LOADING : CHIP_NAME_UNKNOWN),
      onRemove: () => setFilters({ setor: null }),
    });
  }
  return chips;
}
