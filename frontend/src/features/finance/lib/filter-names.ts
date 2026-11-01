import { useQuery } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { harvestQueryOptions } from "@/lib/records/harvests";
import { partnerQueryOptions } from "@/lib/records/partners";
import { plantingName, plantingQueryOptions } from "@/lib/records/plantings";
import { productQueryOptions } from "@/lib/records/products";

import { useCategory } from "../api/categories";
import { MISSING_PARTNER_LABEL, MISSING_PRODUCT_LABEL, useMissingPartner, useMissingProduct } from "./missing-records";

export function usePartnerChipName(id: string | null): string | null {
  const canRead = useCan("partner:read");
  const missing = useMissingPartner(id);
  const query = useQuery({
    ...partnerQueryOptions(id ?? ""),
    enabled: canRead && id !== null && !missing,
    retry: false,
  });
  if (id === null) return null;
  return missing ? MISSING_PARTNER_LABEL : (query.data?.name ?? id);
}

export function useProductChipName(id: string | null): string | null {
  const canRead = useCan("product:read");
  const missing = useMissingProduct(id);
  const query = useQuery({
    ...productQueryOptions(id ?? ""),
    enabled: canRead && id !== null && !missing,
    retry: false,
  });
  if (id === null) return null;
  return missing ? MISSING_PRODUCT_LABEL : (query.data?.name ?? id);
}

export function useHarvestChipName(id: string | null): string | null {
  const canRead = useCan("harvest:read");
  const query = useQuery({
    ...harvestQueryOptions(id ?? ""),
    enabled: canRead && id !== null,
    retry: false,
  });
  if (id === null) return null;
  return query.data?.name ?? id;
}

export function useCategoryChipName(id: string | null): string | null {
  const query = useCategory(id, { enabled: id !== null });
  if (id === null) return null;
  return query.data?.name ?? id;
}

export function usePlantingChipName(id: string | null): string | null {
  const canRead = useCan("field:read");
  const query = useQuery({
    ...plantingQueryOptions(id ?? ""),
    enabled: canRead && id !== null,
    retry: false,
  });
  if (id === null) return null;
  return query.data ? plantingName(query.data) : PLANTING_FALLBACK;
}

const PLANTING_FALLBACK = "Talhão selecionado";
