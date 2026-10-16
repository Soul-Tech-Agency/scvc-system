import { useQuery } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { harvestQueryOptions } from "@/lib/records/harvests";
import { partnerQueryOptions } from "@/lib/records/partners";
import { productQueryOptions } from "@/lib/records/products";

import { isNotFound } from "./page-errors";

export const MISSING_PARTNER_LABEL = "Parceiro não encontrado";
export const MISSING_PRODUCT_LABEL = "Produto não encontrado";

export function useMissingPartner(id: string | null): boolean {
  const canRead = useCan("partner:read");
  const enabled = canRead && id !== null;
  const query = useQuery({ ...partnerQueryOptions(id ?? ""), enabled, retry: false });
  return enabled && isNotFound(query.error);
}

export function useMissingProduct(id: string | null): boolean {
  const canRead = useCan("product:read");
  const enabled = canRead && id !== null;
  const query = useQuery({ ...productQueryOptions(id ?? ""), enabled, retry: false });
  return enabled && isNotFound(query.error);
}

export function useMissingHarvest(id: string | null): boolean {
  const canRead = useCan("harvest:read");
  const enabled = canRead && id !== null;
  const query = useQuery({ ...harvestQueryOptions(id ?? ""), enabled, retry: false });
  return enabled && isNotFound(query.error);
}
