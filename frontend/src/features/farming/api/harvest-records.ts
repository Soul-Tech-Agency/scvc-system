import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import {
  harvestComparisonKeys,
  harvestRecordKeys,
  plantingCostKeys,
  type GrainMerchantTicketParams,
  type HarvestRecordListParams,
} from "./keys";

export const REGISTER_HARVEST_RECORD_PATH = "/harvest-records";

export type HarvestRecord = components["schemas"]["HarvestRecordData"];
export type HarvestRecordTicket = components["schemas"]["HarvestRecordTicketData"];
export type GrainMerchantTickets = components["schemas"]["GrainMerchantTicketsData"];
export type GrainMerchantTicket = components["schemas"]["GrainMerchantTicketData"];
export type HarvestRecordPage = components["schemas"]["HarvestRecordListBody"];
export type RegisterHarvestRecordBody = components["schemas"]["RegisterHarvestRecordBody"];
export type UpdateHarvestRecordBody = components["schemas"]["UpdateHarvestRecordBody"];

export async function fetchHarvestRecords(
  params: HarvestRecordListParams,
  signal?: AbortSignal,
): Promise<HarvestRecordPage> {
  return dataOf(await api.GET("/harvest-records", { params: { query: params }, signal }));
}

export async function fetchHarvestRecord(id: string, signal?: AbortSignal): Promise<HarvestRecord> {
  return dataOf(await api.GET("/harvest-records/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerHarvestRecord(
  body: RegisterHarvestRecordBody,
  key: string,
  companyId?: string,
): Promise<{ record: HarvestRecord; alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_HARVEST_RECORD_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { record: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export function harvestRecordListQueryOptions(params: HarvestRecordListParams) {
  return queryOptions({
    queryKey: harvestRecordKeys.list(params),
    queryFn: ({ signal }) => fetchHarvestRecords(params, signal),
  });
}

export function harvestRecordQueryOptions(id: string) {
  return queryOptions({
    queryKey: harvestRecordKeys.detail(id),
    queryFn: ({ signal }) => fetchHarvestRecord(id, signal),
  });
}

export function useHarvestRecords(params: HarvestRecordListParams, enabled = true) {
  return useQuery({ ...harvestRecordListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function useGrainMerchantTickets(params: GrainMerchantTicketParams, enabled: boolean) {
  return useQuery({
    queryKey: harvestRecordKeys.merchantTicketList(params),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/harvest-records/grain-merchant-tickets", { params: { query: params }, signal })).data,
    enabled,
  });
}

function useInvalidateAfterChange() {
  const queryClient = useQueryClient();
  return () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: harvestRecordKeys.lists() }),
      queryClient.invalidateQueries({ queryKey: harvestRecordKeys.merchantTickets() }),
      queryClient.invalidateQueries({ queryKey: plantingCostKeys.all }),
      queryClient.invalidateQueries({ queryKey: harvestComparisonKeys.all }),
    ]);
}

export function useRegisterHarvestRecord() {
  const queryClient = useQueryClient();
  const invalidate = useInvalidateAfterChange();
  const { companyId, send } = useRegisterKey(REGISTER_HARVEST_RECORD_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterHarvestRecordBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerHarvestRecord(body, key, companyId), answerLost)),
    onSuccess: ({ record, alreadySaved }) => {
      if (!alreadySaved) queryClient.setQueryData(harvestRecordKeys.detail(record.id), record);
      return invalidate();
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void invalidate();
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useUpdateHarvestRecord(id: string) {
  const queryClient = useQueryClient();
  const invalidate = useInvalidateAfterChange();
  return useMutation({
    mutationFn: async (body: UpdateHarvestRecordBody) =>
      dataOf(await api.PATCH("/harvest-records/{id}", { params: { path: { id } }, body })).data,
    onSuccess: (record) => {
      queryClient.setQueryData(harvestRecordKeys.detail(record.id), record);
      return invalidate();
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveHarvestRecord() {
  const queryClient = useQueryClient();
  const invalidate = useInvalidateAfterChange();
  return useMutation({
    mutationFn: async (id: string) => {
      dataOf(await api.DELETE("/harvest-records/{id}", { params: { path: { id } } }));
    },
    onSuccess: (_, id) => {
      queryClient.removeQueries({ queryKey: harvestRecordKeys.detail(id) });
      return invalidate();
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
