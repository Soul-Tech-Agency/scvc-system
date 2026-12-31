import { queryOptions, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import {
  commissionKeys,
  contractKeys,
  fixationKeys,
  saleKeys,
  titleKeys,
  type FixationListParams,
} from "./keys";

export type Fixation = components["schemas"]["FixationData"];
export type FixationPage = components["schemas"]["FixationListBody"];
export type RegisterFixationBody = components["schemas"]["RegisterFixationBody"];

export const CONTRACT_FIXATIONS_PAGE_SIZE = 100;

export async function fetchFixation(id: string, signal?: AbortSignal): Promise<Fixation> {
  return dataOf(await api.GET("/fixations/{id}", { params: { path: { id } }, signal })).data;
}

export async function fetchFixations(params: FixationListParams, signal?: AbortSignal): Promise<FixationPage> {
  return dataOf(await api.GET("/fixations", { params: { query: params }, signal }));
}

export const REGISTER_FIXATION_PATH = "/fixations";

export async function registerFixation(
  body: RegisterFixationBody,
  key: string,
  companyId?: string,
): Promise<{ fixation: Fixation; alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_FIXATION_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { fixation: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export async function removeFixation({ id, reason }: { id: string; reason: string }): Promise<Fixation> {
  return dataOf(await api.DELETE("/fixations/{id}", { params: { path: { id } }, body: { reason } })).data;
}

export function fixationQueryOptions(id: string) {
  return queryOptions({
    queryKey: fixationKeys.detail(id),
    queryFn: ({ signal }) => fetchFixation(id, signal),
  });
}

export function fixationListQueryOptions(params: FixationListParams) {
  return queryOptions({
    queryKey: fixationKeys.list(params),
    queryFn: ({ signal }) => fetchFixations(params, signal),
  });
}

export function useFixation(id: string | null, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...fixationQueryOptions(id ?? ""), enabled: enabled && id !== null, retry: false });
}

export function useContractFixations(contractId: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    ...fixationListQueryOptions({ contract_id: contractId, per_page: CONTRACT_FIXATIONS_PAGE_SIZE }),
    enabled,
  });
}

function refreshFixations(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: fixationKeys.all }),
    queryClient.invalidateQueries({ queryKey: contractKeys.all }),
    queryClient.invalidateQueries({ queryKey: commissionKeys.all }),
    queryClient.invalidateQueries({ queryKey: saleKeys.all }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
  ]);
}

export function useRegisterFixation() {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(REGISTER_FIXATION_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterFixationBody & { answerLost?: boolean }) => {
      const { companyId, send } = keyOf(body.contract_id);
      return send(async (key) => refuseUnexpectedRepeat(await registerFixation(body, key, companyId), answerLost));
    },
    onSuccess: () => refreshFixations(queryClient),
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshFixations(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useRemoveFixation() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeFixation,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshFixations(queryClient),
  });
}
