import { keepPreviousData, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";

import { categoryReportKeys, titleKeys } from "../../api/keys";
import { serviceContractKeys, shortfallChargeKeys } from "./keys";
import type {
  ApproveShortfallChargeBody,
  DismissShortfallChargeBody,
  ShortfallCharge,
  ShortfallChargeList,
  ShortfallChargeListParams,
} from "./types";

export const SHORTFALL_PAGE_SIZE = 20;

export async function fetchShortfallCharges(
  params: ShortfallChargeListParams,
  signal?: AbortSignal,
): Promise<ShortfallChargeList> {
  return dataOf(await api.GET("/waiver-shortfall-charges", { params: { query: params }, signal }));
}

export async function fetchShortfallCharge(id: string, signal?: AbortSignal): Promise<ShortfallCharge> {
  return dataOf(await api.GET("/waiver-shortfall-charges/{id}", { params: { path: { id } }, signal })).data;
}

export function useShortfallCharges(params: ShortfallChargeListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: shortfallChargeKeys.list(params),
    queryFn: ({ signal }) => fetchShortfallCharges(params, signal),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useShortfallCharge(id: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: shortfallChargeKeys.detail(id),
    queryFn: ({ signal }) => fetchShortfallCharge(id, signal),
    enabled,
  });
}

export function refreshShortfallCharges(queryClient: QueryClient, contractId: string) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: shortfallChargeKeys.all }),
    queryClient.invalidateQueries({ queryKey: serviceContractKeys.detail(contractId) }),
  ]);
}

export function useApproveShortfallCharge(charge: Pick<ShortfallCharge, "id" | "service_contract_id">) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: ApproveShortfallChargeBody) =>
      dataOf(await api.POST("/waiver-shortfall-charges/{id}/approve", { params: { path: { id: charge.id } }, body })).data,
    onSuccess: () =>
      Promise.all([
        refreshShortfallCharges(queryClient, charge.service_contract_id),
        queryClient.invalidateQueries({ queryKey: titleKeys.all }),
        queryClient.invalidateQueries({ queryKey: categoryReportKeys.all }),
      ]),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useDismissShortfallCharge(charge: Pick<ShortfallCharge, "id" | "service_contract_id">) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: DismissShortfallChargeBody) =>
      dataOf(await api.POST("/waiver-shortfall-charges/{id}/dismiss", { params: { path: { id: charge.id } }, body })).data,
    onSuccess: () => refreshShortfallCharges(queryClient, charge.service_contract_id),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
