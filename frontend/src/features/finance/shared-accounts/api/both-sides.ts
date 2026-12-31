import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { useRegisterWithKey } from "../../api/card-entries";
import { FINANCE_SCOPE, financeKeys, inCompany } from "../../api/keys";

export type BothSidesTerms = components["schemas"]["BothSidesTermsData"];
export type DifferingBalance = components["schemas"]["DifferingBalanceData"];
type SettleBothSidesBody = components["schemas"]["SettleBothSidesBody"];
type ReverseBothSidesBody = components["schemas"]["ReverseBothSidesBody"];

export const BOTH_SIDES_PATH = "/intercompany-settlements/both-sides";

function bothSidesTermsQueryOptions(titleId: string, companyId?: string) {
  return queryOptions({
    queryKey: inCompany([FINANCE_SCOPE, "both-sides", titleId] as const, companyId),
    queryFn: async ({ signal }) =>
      dataOf(
        await api.GET(BOTH_SIDES_PATH, {
          params: { query: { title_id: titleId } },
          signal,
          headers: companyHeaders(companyId),
        }),
      ).data,
  });
}

export function useBothSidesTerms(titleId: string, companyId?: string) {
  return useQuery(bothSidesTermsQueryOptions(titleId, companyId));
}

export function useDifferingBalances() {
  return useQuery({
    queryKey: [FINANCE_SCOPE, "differing-balances"] as const,
    queryFn: async ({ signal }) => dataOf(await api.GET("/intercompany-settlements/differing", { signal })).data,
  });
}

export function useSettleBothSides() {
  return useRegisterWithKey(BOTH_SIDES_PATH, async (_titleId, body: SettleBothSidesBody, headers) => {
    const result = await api.POST(BOTH_SIDES_PATH, { params: { header: headers }, body, headers });
    const status: number = result.response.status;
    return { pair: dataOf(result).data, alreadySaved: status === 200 };
  });
}

export function useReverseBothSides(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, ...body }: ReverseBothSidesBody & { id: string }) => {
      dataOf(
        await api.POST("/intercompany-settlements/both-sides/{id}/reverse", {
          params: { path: { id } },
          body,
          headers: companyHeaders(companyId),
        }),
      );
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
  });
}
