import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type InvalidateOptions, type QueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";

import { categoryKeys, titleKeys, withdrawalKeys } from "../../api/keys";
import { serviceContractKeys, serviceStatementKeys, shortfallChargeKeys } from "./keys";
import type {
  PreviewStatementBody,
  RegisterServiceContractBody,
  RegisterStatementBody,
  ServiceContract,
  ServiceContractList,
  ServiceContractListParams,
  ServiceStatement,
  ServiceStatementList,
  ServiceTicketLinkList,
  ShortfallCharge,
  StatementListParams,
  StatementPreview,
  TicketLinkListParams,
  TicketLinksResult,
  TicketSummary,
  UpdateServiceContractBody,
} from "./types";

export const REGISTER_SERVICE_CONTRACT_PATH = "/service-contracts";
export const LINKS_PAGE_SIZE = 20;
export const SUGGESTIONS_LIMIT = 100;
export const STATEMENTS_PAGE_SIZE = 100;

export async function fetchServiceContracts(
  params: ServiceContractListParams,
  signal?: AbortSignal,
): Promise<ServiceContractList> {
  return dataOf(await api.GET("/service-contracts", { params: { query: params }, signal }));
}

export async function fetchServiceContract(id: string, signal?: AbortSignal): Promise<ServiceContract> {
  return dataOf(await api.GET("/service-contracts/{id}", { params: { path: { id } }, signal })).data;
}

export function serviceContractQueryOptions(id: string) {
  return queryOptions({
    queryKey: serviceContractKeys.detail(id),
    queryFn: ({ signal }) => fetchServiceContract(id, signal),
  });
}

export function useServiceContracts(params: ServiceContractListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: serviceContractKeys.list(params),
    queryFn: ({ signal }) => fetchServiceContracts(params, signal),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useServiceContract(id: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...serviceContractQueryOptions(id), enabled });
}

export function useNextServiceContractNumber({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: serviceContractKeys.nextNumber(),
    queryFn: async ({ signal }) => dataOf(await api.GET("/service-contracts/next-number", { signal })).data.number,
    enabled,
    staleTime: 0,
    retry: false,
  });
}

export async function fetchTicketLinks(
  id: string,
  params: TicketLinkListParams,
  signal?: AbortSignal,
): Promise<ServiceTicketLinkList> {
  return dataOf(
    await api.GET("/service-contracts/{id}/tickets", { params: { path: { id }, query: params }, signal }),
  );
}

export function useTicketLinks(id: string, params: TicketLinkListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: serviceContractKeys.linkList(id, params),
    queryFn: ({ signal }) => fetchTicketLinks(id, params, signal),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export type SuggestionPage = { data: TicketSummary[]; next_cursor: string | null };

export async function fetchSuggestions(id: string, after: string | null, signal?: AbortSignal): Promise<SuggestionPage> {
  return dataOf(
    await api.GET("/service-contracts/{id}/ticket-suggestions", {
      params: { path: { id }, query: { limit: SUGGESTIONS_LIMIT, ...(after ? { after } : {}) } },
      signal,
    }),
  );
}

export async function fetchStatements(params: StatementListParams, signal?: AbortSignal): Promise<ServiceStatementList> {
  return dataOf(await api.GET("/service-statements", { params: { query: params }, signal }));
}

export function useContractStatements(contractId: string, { enabled = true }: { enabled?: boolean } = {}) {
  const params: StatementListParams = { service_contract_id: contractId, per_page: STATEMENTS_PAGE_SIZE };
  return useQuery({
    queryKey: serviceStatementKeys.list(params),
    queryFn: ({ signal }) => fetchStatements(params, signal),
    enabled,
  });
}

export async function fetchStatement(id: string, signal?: AbortSignal): Promise<ServiceStatement> {
  return dataOf(await api.GET("/service-statements/{id}", { params: { path: { id } }, signal })).data;
}

export function useStatement(id: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: serviceStatementKeys.detail(id),
    queryFn: ({ signal }) => fetchStatement(id, signal),
    enabled,
  });
}

export function refreshContract(queryClient: QueryClient, id: string, options?: InvalidateOptions) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: serviceContractKeys.detail(id) }, options),
    queryClient.invalidateQueries({ queryKey: serviceContractKeys.lists() }, options),
    queryClient.invalidateQueries({ queryKey: serviceContractKeys.links(id) }, options),
    queryClient.invalidateQueries({ queryKey: serviceContractKeys.suggestions(id) }, options),
    queryClient.invalidateQueries({ queryKey: shortfallChargeKeys.all }, options),
  ]);
}

function refreshStatements(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: serviceStatementKeys.all }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
  ]);
}

async function registerServiceContract(body: RegisterServiceContractBody, key: string, companyId?: string) {
  const result = await api.POST(REGISTER_SERVICE_CONTRACT_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { contract: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export function useRegisterServiceContract() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_SERVICE_CONTRACT_PATH);
  const refresh = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: serviceContractKeys.lists() }),
      queryClient.invalidateQueries({ queryKey: serviceContractKeys.nextNumber() }),
      queryClient.invalidateQueries({ queryKey: categoryKeys.all }),
    ]);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterServiceContractBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerServiceContract(body, key, companyId), answerLost)),
    onSuccess: ({ contract, alreadySaved }) => {
      if (!alreadySaved) queryClient.setQueryData(serviceContractKeys.detail(contract.id), contract);
      return refresh();
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refresh();
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useUpdateServiceContract(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: UpdateServiceContractBody) =>
      dataOf(await api.PATCH("/service-contracts/{id}", { params: { path: { id } }, body })).data,
    onSuccess: (contract) => {
      queryClient.setQueryData(serviceContractKeys.detail(id), contract);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: serviceContractKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: withdrawalKeys.all }),
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useCloseServiceContract() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (id: string) =>
      dataOf(await api.POST("/service-contracts/{id}/close", { params: { path: { id } } })).data,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: (_data, _error, id) => refreshContract(queryClient, id),
  });
}

export function useReopenServiceContract() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, version, reason }: { id: string; version: number; reason: string }) =>
      dataOf(await api.POST("/service-contracts/{id}/reopen", { params: { path: { id } }, body: { version, reason } }))
        .data,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: (_data, _error, { id }) => refreshContract(queryClient, id),
  });
}

export function useRemoveServiceContract() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (id: string) => {
      await api.DELETE("/service-contracts/{id}", { params: { path: { id } } });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: (_data, _error, id) =>
      queryClient.invalidateQueries({
        queryKey: serviceContractKeys.all,
        predicate: (query) => query.queryKey[2] !== "detail" || query.queryKey[3] !== id,
      }),
  });
}

export function useLinkTickets(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (ticketIds: string[]): Promise<TicketLinksResult> =>
      dataOf(
        await api.POST("/service-contracts/{id}/tickets", { params: { path: { id } }, body: { ticket_ids: ticketIds } }),
      ),
    onSuccess: () => refreshContract(queryClient, id),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUnlinkTicket(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (ticketId: string): Promise<ShortfallCharge | null> =>
      dataOf(
        await api.DELETE("/service-contracts/{id}/tickets/{ticket_id}", {
          params: { path: { id, ticket_id: ticketId } },
        }),
      ).data.shortfall_charge,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshContract(queryClient, id),
  });
}

export async function previewStatement(body: PreviewStatementBody): Promise<StatementPreview> {
  return dataOf(await api.POST("/service-statements/preview", { body })).data;
}

export function usePreviewStatement() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: previewStatement,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRegisterStatement() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: RegisterStatementBody) => dataOf(await api.POST("/service-statements", { body })).data,
    onSuccess: (statement) => {
      queryClient.setQueryData(serviceStatementKeys.detail(statement.id), statement);
      return Promise.all([
        refreshStatements(queryClient),
        refreshContract(queryClient, statement.service_contract_id),
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useReverseStatement() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (statement: Pick<ServiceStatement, "id" | "service_contract_id">) =>
      dataOf(await api.POST("/service-statements/{id}/reverse", { params: { path: { id: statement.id } } })).data,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: (_data, _error, statement) =>
      Promise.all([refreshStatements(queryClient), refreshContract(queryClient, statement.service_contract_id)]),
  });
}
