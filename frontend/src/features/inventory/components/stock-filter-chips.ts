import { useQuery } from "@tanstack/react-query";

import type { FilterChip } from "@/components/shared/filter-chips";
import { useCan } from "@/lib/account/active-company-context";
import { harvestQueryOptions } from "@/lib/records/harvests";
import { partnerQueryOptions } from "@/lib/records/partners";

import { COMPANY_STOCK_LABEL, WITHOUT_HARVEST_LABEL } from "../lib/labels";
import { COMPANY_OWNER, WITHOUT_HARVEST } from "../lib/stock-params";

export const UNKNOWN_FILTER_VALUE = "não encontrado";
export const LOADING_FILTER_VALUE = "…";

type Setter = (patch: Record<string, null>) => void;

export function useOwnerName(owner: string | null): string | null {
  const canRead = useCan("partner:read");
  const isPartner = owner !== null && owner !== COMPANY_OWNER;
  const partner = useQuery({ ...partnerQueryOptions(isPartner ? owner : ""), enabled: isPartner && canRead });
  if (owner === null) return null;
  if (owner === COMPANY_OWNER) return COMPANY_STOCK_LABEL;
  if (partner.data) return partner.data.name;
  return partner.isPending && canRead ? LOADING_FILTER_VALUE : UNKNOWN_FILTER_VALUE;
}

export function useHarvestName(harvest: string | null): string | null {
  const canRead = useCan("harvest:read");
  const isHarvest = harvest !== null && harvest !== WITHOUT_HARVEST;
  const record = useQuery({ ...harvestQueryOptions(isHarvest ? harvest : ""), enabled: isHarvest && canRead });
  if (harvest === null) return null;
  if (harvest === WITHOUT_HARVEST) return WITHOUT_HARVEST_LABEL;
  if (record.data) return record.data.name;
  return record.isPending && canRead ? LOADING_FILTER_VALUE : UNKNOWN_FILTER_VALUE;
}

export function stockChip(
  key: string,
  label: string,
  value: string | null,
  setFilters: Setter,
  patch: Record<string, null>,
): FilterChip[] {
  return value === null ? [] : [{ key, label, value, onRemove: () => setFilters(patch) }];
}
