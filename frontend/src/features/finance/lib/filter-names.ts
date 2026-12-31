import { useQuery, type UseQueryResult } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { harvestQueryOptions } from "@/lib/records/harvests";
import { MACHINE_PICKER_PAGE_SIZE, machineListQueryOptions } from "@/lib/records/machines";
import { partnerQueryOptions } from "@/lib/records/partners";
import { plantingName, plantingQueryOptions } from "@/lib/records/plantings";
import { productQueryOptions } from "@/lib/records/products";

import { useCategory } from "../api/categories";
import { useHidesPay } from "./hidden-pay";
import { useMissingHarvest, useMissingPartner, useMissingProduct } from "./missing-records";

export const CHIP_NAME_LOADING = "…";
export const CHIP_NAME_UNKNOWN = "não encontrado";
export const CHIP_NAME_HIDDEN = "selecionado";
export const CATEGORY_NAME_UNKNOWN = "não encontrada";

type NamedQuery = Pick<UseQueryResult<{ name: string }>, "data" | "isPending">;

export function chipNameOf(
  id: string | null,
  canRead: boolean,
  missing: boolean,
  query: NamedQuery,
): string | null {
  if (id === null) return null;
  if (!canRead) return CHIP_NAME_HIDDEN;
  if (missing) return CHIP_NAME_UNKNOWN;
  if (query.data) return query.data.name;
  return query.isPending ? CHIP_NAME_LOADING : CHIP_NAME_UNKNOWN;
}

export function usePartnerChipName(id: string | null): string | null {
  const canRead = useCan("partner:read");
  const missing = useMissingPartner(id);
  const query = useQuery({
    ...partnerQueryOptions(id ?? ""),
    enabled: canRead && id !== null && !missing,
    retry: false,
  });
  return chipNameOf(id, canRead, missing, query);
}

export function useProductChipName(id: string | null): string | null {
  const canRead = useCan("product:read");
  const missing = useMissingProduct(id);
  const query = useQuery({
    ...productQueryOptions(id ?? ""),
    enabled: canRead && id !== null && !missing,
    retry: false,
  });
  return chipNameOf(id, canRead, missing, query);
}

export function useHarvestChipName(id: string | null): string | null {
  const canRead = useCan("harvest:read");
  const missing = useMissingHarvest(id);
  const query = useQuery({
    ...harvestQueryOptions(id ?? ""),
    enabled: canRead && id !== null && !missing,
    retry: false,
  });
  return chipNameOf(id, canRead, missing, query);
}

export function useCategoryChipName(id: string | null): string | null {
  const query = useCategory(id, { enabled: id !== null });
  const hidesPay = useHidesPay();
  const isUnknown = query.isError || (hidesPay && query.data?.is_payroll);
  return isUnknown ? CATEGORY_NAME_UNKNOWN : chipNameOf(id, true, false, query);
}

export function usePlantingChipName(id: string | null): string | null {
  const canRead = useCan("field:read");
  const query = useQuery({
    ...plantingQueryOptions(id ?? ""),
    enabled: canRead && id !== null,
    retry: false,
  });
  const named = query.data ? { data: { name: plantingName(query.data) }, isPending: false } : query;
  return chipNameOf(id, canRead, query.isError, named);
}

export function useMachineChipName(id: string | null): string | null {
  const canRead = useCan("field:read");
  const query = useQuery({
    ...machineListQueryOptions({ per_page: MACHINE_PICKER_PAGE_SIZE }),
    enabled: canRead && id !== null,
    retry: false,
  });
  const machine = query.data?.data.find((each) => each.id === id);
  return chipNameOf(id, canRead, query.isError, { data: machine, isPending: query.isPending });
}
