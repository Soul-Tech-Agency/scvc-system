import { useQuery } from "@tanstack/react-query";

import { accountKeys } from "@/lib/account/keys";
import { api, dataOf } from "@/lib/api/client";
import { isUnauthenticated } from "@/lib/query-client";

const REFRESH_MS = 60_000;

export function usePaymentAccountChangesQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: ["party", "payment-account-changes"],
    queryFn: async ({ signal }) => dataOf(await api.GET("/payment-account-changes", { signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}

export function useCompaniesPaymentAccountChanges(enabled: boolean): ReadonlyMap<string, number> {
  const { data } = useQuery({
    queryKey: accountKeys.paymentAccountChanges(),
    queryFn: async ({ signal }) => dataOf(await api.GET("/payment-account-changes/companies", { signal })).data,
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : REFRESH_MS),
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
  return new Map<string, number>(enabled ? data?.map(({ company_id, total }) => [company_id, total]) : undefined);
}
