import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { ApiError } from "@/lib/api/api-error";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { CONTRACT_NOTICES_KEY } from "@/lib/records/contract-notices";

import {
  commissionKeys,
  contractKeys,
  contractLinkKeys,
  contractNumberKeys,
  contractsTotalsKeys,
  titleKeys,
  type ContractListParams,
} from "./keys";

export const REGISTER_CONTRACT_PATH = "/contracts";

export type Contract = components["schemas"]["ContractData"];
export type ContractBrokerage = components["schemas"]["ContractBrokerageData"];
export type ContractPage = components["schemas"]["ContractListBody"];
type RegisterContractWire = components["schemas"]["RegisterContractBody"];
export type RegisterContractBody = Omit<RegisterContractWire, "quantity"> & { quantity?: number; agreed_value?: number };
export type UpdateContractBody = components["schemas"]["UpdateContractBody"] & { agreed_value?: number };
export type BrokerageBody = components["schemas"]["BrokerageBody"];
export type QualityItemBody = components["schemas"]["QualityItemBody"];
export type Barter = components["schemas"]["BarterData"];
export type BarterPurchase = components["schemas"]["BarterPurchaseData"] & { no_longer_owed_amount?: number | null };
export type ContractChargeBody = components["schemas"]["ContractChargeBody"];

export const CANDIDATES_PAGE_SIZE = 100;

export class RemovedContractError extends ApiError {
  readonly contract: Contract;

  constructor(contract: Contract) {
    super({ status: 404, code: "not_found", message: "Este contrato foi removido." });
    this.contract = contract;
  }
}

export async function fetchNextContractNumber(kind: string, signal?: AbortSignal): Promise<string> {
  return dataOf(await api.GET("/contracts/next-number", { params: { query: { kind } }, signal })).data.number;
}

export function useNextContractNumber(kind: string | null, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: contractNumberKeys.next(kind ?? ""),
    queryFn: ({ signal }) => fetchNextContractNumber(kind ?? "", signal),
    enabled: enabled && kind !== null,
    staleTime: 0,
    retry: false,
  });
}

export async function fetchContracts(params: ContractListParams, signal?: AbortSignal): Promise<ContractPage> {
  return dataOf(await api.GET("/contracts", { params: { query: params }, signal }));
}

export async function fetchContract(id: string, signal?: AbortSignal): Promise<Contract> {
  const contract = dataOf(await api.GET("/contracts/{id}", { params: { path: { id } }, signal })).data;
  if (contract.deleted_at) throw new RemovedContractError(contract);
  return contract;
}

export async function registerContract(body: RegisterContractBody, key: string, companyId?: string) {
  const result = await api.POST(REGISTER_CONTRACT_PATH, {
    body: body as RegisterContractWire,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { contract: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export async function updateContract(id: string, body: UpdateContractBody): Promise<Contract> {
  return dataOf(await api.PATCH("/contracts/{id}", { params: { path: { id } }, body })).data;
}

export async function closeContract({ id, charge }: { id: string; charge?: ContractChargeBody }): Promise<Contract> {
  const params = { path: { id } };
  return dataOf(await api.POST("/contracts/{id}/close", { params, ...(charge ? { body: { charge } } : {}) })).data;
}

export async function reopenContract({ id, reason }: { id: string; reason: string }): Promise<Contract> {
  const params = { path: { id } };
  return dataOf(await api.POST("/contracts/{id}/reopen", { params, body: { reason } })).data;
}

export async function tolerateContract({ id, tolerated }: { id: string; tolerated: boolean }): Promise<Contract> {
  const params = { path: { id } };
  return dataOf(await api.POST("/contracts/{id}/tolerance", { params, body: { tolerated } })).data;
}

export async function setContractTolerancePercent({ id, percent }: { id: string; percent: string | null }): Promise<Contract> {
  const params = { path: { id } };
  return dataOf(await api.POST("/contracts/{id}/tolerance-percent", { params, body: { percent } })).data;
}

export async function removeContract({ id, reason }: { id: string; reason: string }): Promise<Contract> {
  return dataOf(await api.DELETE("/contracts/{id}", { params: { path: { id } }, body: { reason } })).data;
}

export async function restoreContract({ id, version }: { id: string; version: number }): Promise<Contract> {
  return dataOf(await api.POST("/contracts/{id}/restore", { params: { path: { id } }, body: { version } })).data;
}

export function contractListQueryOptions(params: ContractListParams) {
  return queryOptions({
    queryKey: contractKeys.list(params),
    queryFn: ({ signal }) => fetchContracts(params, signal),
  });
}

export function contractQueryOptions(id: string) {
  return queryOptions({
    queryKey: contractKeys.detail(id),
    queryFn: ({ signal }) => fetchContract(id, signal),
  });
}

export function useContracts(params: ContractListParams) {
  return useQuery({ ...contractListQueryOptions(params), placeholderData: keepPreviousData });
}

const CLOSED_WITH_BALANCE: ContractListParams = { status: "closed", advance_balance: "true", per_page: 1 };

export function useClosedWithBalanceCount({ enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: [...contractKeys.list(CLOSED_WITH_BALANCE), "count"] as const,
    queryFn: async ({ signal }) => (await fetchContracts(CLOSED_WITH_BALANCE, signal)).meta.total,
    enabled,
  });
}

export function useContract(id: string) {
  return useQuery(contractQueryOptions(id));
}

export type CandidateFilters = {
  kind: "purchase" | "sale";
  partnerId?: string | null;
  productId?: string | null;
  harvestId?: string | null;
};

export function candidateParams(filters: CandidateFilters): ContractListParams {
  return {
    kind: filters.kind,
    status: "open",
    per_page: CANDIDATES_PAGE_SIZE,
    ...(filters.partnerId ? { partner_id: filters.partnerId } : {}),
    ...(filters.productId ? { product_id: filters.productId } : {}),
    ...(filters.harvestId ? { harvest_id: filters.harvestId } : {}),
  };
}

export function useContractCandidates(filters: CandidateFilters, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...contractListQueryOptions(candidateParams(filters)), enabled });
}

function refreshContracts(queryClient: QueryClient) {
  return queryClient.invalidateQueries({ queryKey: contractKeys.all });
}

function refreshBrokerages(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: commissionKeys.all }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
    queryClient.invalidateQueries({ queryKey: contractNumberKeys.all }),
  ]);
}

export function useRegisterContract() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_CONTRACT_PATH);
  const refresh = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: contractKeys.lists() }),
      queryClient.invalidateQueries({ queryKey: contractsTotalsKeys.all }),
      refreshBrokerages(queryClient),
    ]);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterContractBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerContract(body, key, companyId), answerLost)),
    onSuccess: ({ contract, alreadySaved }) => {
      if (!alreadySaved) queryClient.setQueryData(contractKeys.detail(contract.id), contract);
      return refresh();
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refresh();
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useUpdateContract(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateContractBody) => updateContract(id, body),
    onSuccess: (contract) => {
      queryClient.setQueryData(contractKeys.detail(id), contract);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: contractKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: contractsTotalsKeys.all }),
        queryClient.invalidateQueries({ queryKey: contractLinkKeys.all }),
        queryClient.invalidateQueries({ queryKey: CONTRACT_NOTICES_KEY }),
        refreshBrokerages(queryClient),
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useReopenContract() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: reopenContract,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () =>
      Promise.all([refreshContracts(queryClient), queryClient.invalidateQueries({ queryKey: titleKeys.all })]),
  });
}

export function useCloseContract() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: closeContract,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () =>
      Promise.all([
        refreshContracts(queryClient),
        queryClient.invalidateQueries({ queryKey: contractLinkKeys.all }),
        queryClient.invalidateQueries({ queryKey: titleKeys.all }),
      ]),
  });
}

export function useTolerateContract() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: tolerateContract,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshContracts(queryClient),
  });
}

export function useSetContractTolerancePercent() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: setContractTolerancePercent,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshContracts(queryClient),
  });
}

export function useRemoveContract() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeContract,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: (_contract, error, { id }) =>
      Promise.all([
        queryClient.invalidateQueries({
          queryKey: contractKeys.all,
          predicate: (query) => query.queryKey[3] !== id,
        }),
        queryClient.invalidateQueries({ queryKey: contractKeys.detail(id), refetchType: error ? "active" : "none" }),
        queryClient.invalidateQueries({ queryKey: contractLinkKeys.all }),
        refreshBrokerages(queryClient),
      ]),
  });
}

export function useRestoreContract() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: restoreContract,
    onSuccess: (contract) => {
      queryClient.setQueryData(contractKeys.detail(contract.id), contract);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () =>
      Promise.all([
        refreshContracts(queryClient),
        queryClient.invalidateQueries({ queryKey: contractNumberKeys.all }),
      ]),
  });
}
