import { useQuery } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { chipNameOf } from "@/lib/chip-name";
import { harvestQueryOptions } from "@/lib/records/harvests";
import { partnerQueryOptions } from "@/lib/records/partners";
import { productQueryOptions } from "@/lib/records/products";

export function useProductChipName(id: string | null): string | null {
  const canRead = useCan("product:read");
  const query = useQuery({ ...productQueryOptions(id ?? ""), enabled: canRead && id !== null, retry: false });
  return chipNameOf(id, canRead, query.isError, query);
}

export function usePartnerChipName(id: string | null): string | null {
  const canRead = useCan("partner:read");
  const query = useQuery({ ...partnerQueryOptions(id ?? ""), enabled: canRead && id !== null, retry: false });
  return chipNameOf(id, canRead, query.isError, query);
}

export function useHarvestChipName(id: string | null): string | null {
  const canRead = useCan("harvest:read");
  const query = useQuery({ ...harvestQueryOptions(id ?? ""), enabled: canRead && id !== null, retry: false });
  return chipNameOf(id, canRead, query.isError, query);
}
