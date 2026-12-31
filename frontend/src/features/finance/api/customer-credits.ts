import { useMutation, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { cashForecastKeys } from "./cash-forecast";
import { refreshAfterSettlement } from "./settlements";

export type CustomerCredit = components["schemas"]["TitleCustomerCreditData"];
export type CustomerCreditMove = components["schemas"]["TitleCustomerCreditMoveData"];
type MovedBody = components["schemas"]["CustomerCreditMoveBody"];
type UseBody = components["schemas"]["UseCustomerCreditBody"];
type ReturnBody = components["schemas"]["ReturnCustomerCreditBody"];

function useCreditMutation<T>(send: (request: T) => Promise<MovedBody>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: send,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () =>
      Promise.all([
        refreshAfterSettlement(queryClient),
        queryClient.invalidateQueries({ queryKey: cashForecastKeys.all }),
      ]),
  });
}

export function useUseCredit(creditId: string, companyId: string | undefined) {
  return useCreditMutation(async (body: UseBody) =>
    dataOf(
      await api.POST("/partner-credits/{id}/use", {
        params: { path: { id: creditId } },
        body,
        headers: companyHeaders(companyId),
      }),
    ),
  );
}

export function useReturnCredit(creditId: string, companyId: string | undefined) {
  return useCreditMutation(async (body: ReturnBody) =>
    dataOf(
      await api.POST("/partner-credits/{id}/return", {
        params: { path: { id: creditId } },
        body,
        headers: companyHeaders(companyId),
      }),
    ),
  );
}

export function useUndoCreditMove(companyId: string | undefined) {
  return useCreditMutation(async ({ creditId, moveId, ...body }: { creditId: string; moveId: string; reason: string; load_sale_id?: string }) =>
    dataOf(
      await api.DELETE("/partner-credits/{id}/moves/{move_id}", {
        params: { path: { id: creditId, move_id: moveId } },
        body,
        headers: companyHeaders(companyId),
      }),
    ),
  );
}
