import { queryOptions, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { contractKeys, contractLinkKeys, type ContractLinkListParams } from "./keys";

export type ContractLink = components["schemas"]["ContractLinkData"];
export type LinkedContract = components["schemas"]["LinkedContractData"];
export type ContractLinkPage = components["schemas"]["ContractLinkListBody"];
export type RegisterContractLinkBody = components["schemas"]["RegisterContractLinkBody"];
export type RemovedContractLink = components["schemas"]["RemovedContractLinkData"];

export const CONTRACT_LINKS_PAGE_SIZE = 100;

export async function fetchContractLinks(
  params: ContractLinkListParams,
  signal?: AbortSignal,
): Promise<ContractLinkPage> {
  return dataOf(await api.GET("/contract-links", { params: { query: params }, signal }));
}

export async function registerContractLink(body: RegisterContractLinkBody): Promise<ContractLink> {
  return dataOf(await api.POST("/contract-links", { body })).data;
}

export async function updateContractLink(id: string, quantity: number): Promise<ContractLink> {
  return dataOf(
    await api.PATCH("/contract-links/{id}", { params: { path: { id } }, body: { quantity } }),
  ).data;
}

export async function removeContractLink(id: string): Promise<RemovedContractLink> {
  return dataOf(await api.DELETE("/contract-links/{id}", { params: { path: { id } } })).data;
}

export function linksParams(contract: { id: string; kind: string }): ContractLinkListParams {
  return {
    per_page: CONTRACT_LINKS_PAGE_SIZE,
    ...(contract.kind === "sale" ? { sale_contract_id: contract.id } : { purchase_contract_id: contract.id }),
  };
}

export function contractLinkListQueryOptions(params: ContractLinkListParams) {
  return queryOptions({
    queryKey: contractLinkKeys.list(params),
    queryFn: ({ signal }) => fetchContractLinks(params, signal),
  });
}

export function useContractLinks(
  contract: { id: string; kind: string },
  { enabled = true }: { enabled?: boolean } = {},
) {
  return useQuery({ ...contractLinkListQueryOptions(linksParams(contract)), enabled });
}

function refreshLinks(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: contractLinkKeys.all }),
    queryClient.invalidateQueries({ queryKey: contractKeys.all }),
  ]);
}

export function useRegisterContractLink() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerContractLink,
    onSuccess: () => refreshLinks(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUpdateContractLink() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, quantity }: { id: string; quantity: number }) => updateContractLink(id, quantity),
    onSuccess: () => refreshLinks(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveContractLink() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeContractLink,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshLinks(queryClient),
  });
}
