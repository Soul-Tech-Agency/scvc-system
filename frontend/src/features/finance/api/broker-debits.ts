import { keepPreviousData, useMutation, useQuery, useQueryClient, type QueryClient, type QueryKey } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { brokerDebitKeys, categoryKeys, contractKeys, titleKeys, type BrokerDebitListParams } from "./keys";

export type BrokerDebit = components["schemas"]["BrokerDebitData"];
export type BrokerDebitDetail = components["schemas"]["BrokerDebitDetailData"];
export type BrokerDebitEvent = components["schemas"]["BrokerDebitEventData"];
export type BrokerDebitPage = components["schemas"]["BrokerDebitListBody"];
type ConfirmBody = components["schemas"]["ConfirmBrokerDebitBody"];
type DeclineBody = components["schemas"]["DeclineBrokerDebitBody"];

export const BROKER_DEBIT_CHANGED = "broker_debit_changed";

export async function fetchBrokerDebits(params: BrokerDebitListParams, signal?: AbortSignal): Promise<BrokerDebitPage> {
  return dataOf(await api.GET("/broker-debits", { params: { query: params }, signal }));
}

export async function fetchBrokerDebit(id: string, signal?: AbortSignal): Promise<BrokerDebitDetail> {
  return dataOf(await api.GET("/broker-debits/{id}", { params: { path: { id } }, signal })).data;
}

export function useBrokerDebits(params: BrokerDebitListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    enabled,
    queryKey: brokerDebitKeys.list(params),
    queryFn: ({ signal }) => fetchBrokerDebits(params, signal),
    placeholderData: keepPreviousData,
  });
}

export function useBrokerDebit(id: string) {
  return useQuery({
    queryKey: brokerDebitKeys.detail(id),
    queryFn: ({ signal }) => fetchBrokerDebit(id, signal),
  });
}

function refresh(queryClient: QueryClient, keys: readonly QueryKey[]) {
  return Promise.all(keys.map((queryKey) => queryClient.invalidateQueries({ queryKey })));
}

export function refreshBrokerDebits(queryClient: QueryClient) {
  return refresh(queryClient, [brokerDebitKeys.all]);
}

export function useConfirmBrokerDebit() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, ...body }: ConfirmBody & { id: string }) =>
      dataOf(await api.POST("/broker-debits/{id}/confirm", { params: { path: { id } }, body })).data,
    onSuccess: () => refresh(queryClient, [brokerDebitKeys.all, contractKeys.all, titleKeys.all, categoryKeys.all]),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useDeclineBrokerDebit() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, ...body }: DeclineBody & { id: string }) =>
      dataOf(await api.POST("/broker-debits/{id}/decline", { params: { path: { id } }, body })).data,
    onSuccess: () => refresh(queryClient, [brokerDebitKeys.all, contractKeys.all]),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
