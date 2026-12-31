import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { brokerDebitKeys, type BrokerDebitListParams } from "./keys";

export type BrokerDebit = components["schemas"]["BrokerDebitData"];
export type BrokerDebitDetail = components["schemas"]["BrokerDebitDetailData"];
export type BrokerDebitEvent = components["schemas"]["BrokerDebitEventData"];
export type BrokerDebitPage = components["schemas"]["BrokerDebitListBody"];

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
