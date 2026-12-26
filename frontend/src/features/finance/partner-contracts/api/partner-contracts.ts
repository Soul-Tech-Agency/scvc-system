import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";

import { partnerApi } from "./client";
import { partnerContractKeys } from "./keys";
import type {
  PartnerContract,
  PartnerContractList,
  PartnerContractListParams,
  RegisterPartnerContractBody,
  SellerBalanceParams,
  UpdatePartnerContractBody,
} from "./types";

export const REGISTER_PARTNER_CONTRACT_PATH = "/partner-contracts";

export async function fetchPartnerContracts(
  params: PartnerContractListParams,
  signal?: AbortSignal,
): Promise<PartnerContractList> {
  return dataOf(await partnerApi.GET("/partner-contracts", { params: { query: params }, signal }));
}

export async function fetchPartnerContract(id: string, signal?: AbortSignal): Promise<PartnerContract> {
  return dataOf(await partnerApi.GET("/partner-contracts/{id}", { params: { path: { id } }, signal })).data;
}

export function partnerContractListQueryOptions(params: PartnerContractListParams) {
  return queryOptions({
    queryKey: partnerContractKeys.list(params),
    queryFn: ({ signal }) => fetchPartnerContracts(params, signal),
  });
}

export function partnerContractQueryOptions(id: string) {
  return queryOptions({
    queryKey: partnerContractKeys.detail(id),
    queryFn: ({ signal }) => fetchPartnerContract(id, signal),
  });
}

export function usePartnerContracts(params: PartnerContractListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...partnerContractListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function usePartnerContract(id: string) {
  return useQuery(partnerContractQueryOptions(id));
}

export function useNextPartnerContractNumber({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: partnerContractKeys.nextNumber(),
    queryFn: async ({ signal }) => dataOf(await partnerApi.GET("/partner-contracts/next-number", { signal })).data.number,
    enabled,
    staleTime: 0,
    retry: false,
  });
}

export function useContractSellers({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: partnerContractKeys.sellers(),
    queryFn: async ({ signal }) => dataOf(await partnerApi.GET("/partner-contracts/sellers", { signal })).data,
    enabled,
  });
}

export function useEligibleSellers({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: partnerContractKeys.eligibleSellers(),
    queryFn: async ({ signal }) => dataOf(await partnerApi.GET("/partner-contracts/eligible-sellers", { signal })).data,
    enabled,
  });
}

export function useSellerBalance(params: SellerBalanceParams | null) {
  return useQuery({
    queryKey: partnerContractKeys.sellerBalance(params ?? { seller_id: "", product_id: "", harvest_id: "" }),
    queryFn: async ({ signal }) =>
      dataOf(await partnerApi.GET("/partner-contracts/seller-balance", { params: { query: params as SellerBalanceParams }, signal }))
        .data,
    enabled: params !== null,
    staleTime: 0,
    retry: false,
  });
}

function refreshLists(queryClient: QueryClient) {
  return queryClient.invalidateQueries({ queryKey: partnerContractKeys.lists() });
}

async function registerPartnerContract(body: RegisterPartnerContractBody, key: string, companyId?: string) {
  const result = await api.POST(REGISTER_PARTNER_CONTRACT_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { contract: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export function useRegisterPartnerContract() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_PARTNER_CONTRACT_PATH);
  const refresh = () =>
    Promise.all([
      refreshLists(queryClient),
      queryClient.invalidateQueries({ queryKey: partnerContractKeys.nextNumber() }),
      queryClient.invalidateQueries({ queryKey: partnerContractKeys.sellers() }),
    ]);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterPartnerContractBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerPartnerContract(body, key, companyId), answerLost)),
    onSuccess: ({ contract, alreadySaved }) => {
      if (!alreadySaved) queryClient.setQueryData(partnerContractKeys.detail(contract.id), contract);
      return refresh();
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refresh();
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useUpdatePartnerContract(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: UpdatePartnerContractBody) =>
      dataOf(await partnerApi.PATCH("/partner-contracts/{id}", { params: { path: { id } }, body })).data,
    onSuccess: (contract) => {
      queryClient.setQueryData(partnerContractKeys.detail(id), contract);
      return refreshLists(queryClient);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

type VersionedId = { id: string; version: number };

function useStatusChange(path: "/partner-contracts/{id}/close" | "/partner-contracts/{id}/reopen") {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, version }: VersionedId) =>
      dataOf(await partnerApi.POST(path, { params: { path: { id } }, body: { version } })).data,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () =>
      Promise.all([
        refreshLists(queryClient),
        queryClient.invalidateQueries({ queryKey: partnerContractKeys.details() }),
      ]),
  });
}

export function useClosePartnerContract() {
  return useStatusChange("/partner-contracts/{id}/close");
}

export function useReopenPartnerContract() {
  return useStatusChange("/partner-contracts/{id}/reopen");
}

export function useRemovePartnerContract() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, version }: VersionedId) => {
      await partnerApi.DELETE("/partner-contracts/{id}", { params: { path: { id }, query: { version } } });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: (_data, _error, { id }) =>
      queryClient.invalidateQueries({
        queryKey: partnerContractKeys.all,
        predicate: (query) => query.queryKey[2] !== "detail" || query.queryKey[3] !== id,
      }),
  });
}
