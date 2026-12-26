import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { useRegisterWithKey } from "./card-entries";
import { cardLabelKeys, financeKeys, inCompany, type CardLabelListParams } from "./keys";

type Schemas = components["schemas"];

export type CardLabel = Schemas["CardLabelData"];
export type RegisterPaidByOtherBody = Schemas["RegisterPaidByOtherBody"];

export const CARD_LABELS_PATH = "/card-labels";
export const PAID_BY_OTHER_PATH = "/titles/{id}/paid-by-other";

const ALL_LABELS_PARAMS: CardLabelListParams = { page: 1, per_page: 100 };

export function useCardLabels({ enabled = true, companyId }: { enabled?: boolean; companyId?: string } = {}) {
  return useQuery({
    queryKey: inCompany(cardLabelKeys.list(ALL_LABELS_PARAMS), companyId),
    queryFn: async ({ signal }) =>
      dataOf(
        await api.GET(CARD_LABELS_PATH, {
          params: { query: ALL_LABELS_PARAMS },
          signal,
          headers: companyHeaders(companyId),
        }),
      ),
    enabled,
  });
}

export function useRegisterCardLabel() {
  return useRegisterWithKey<Schemas["RegisterCardLabelBody"], { label: CardLabel; alreadySaved: boolean }>(
    CARD_LABELS_PATH,
    async (_id, body, headers) => {
      const result = await api.POST(CARD_LABELS_PATH, { body, headers });
      const status: number = result.response.status;
      return { label: dataOf(result).data, alreadySaved: status === 200 };
    },
  );
}

export function useRenameCardLabel(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, ...body }: Schemas["UpdateCardLabelBody"] & { id: string }) =>
      dataOf(
        await api.PATCH("/card-labels/{id}", {
          params: { path: { id } },
          body,
          headers: companyHeaders(companyId),
        }),
      ).data,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveCardLabel(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (id: string) => {
      await api.DELETE("/card-labels/{id}", { params: { path: { id } }, headers: companyHeaders(companyId) });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: cardLabelKeys.all }),
  });
}

export function useRegisterPaidByOther() {
  return useRegisterWithKey<RegisterPaidByOtherBody, { alreadySaved: boolean }>(
    PAID_BY_OTHER_PATH,
    async (id, body, headers) => {
      const result = await api.POST(PAID_BY_OTHER_PATH, { params: { path: { id } }, body, headers });
      const status: number = result.response.status;
      dataOf(result);
      return { alreadySaved: status === 200 };
    },
  );
}

export function useUndoPaidByOther(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ titleId, number }: { titleId: string; number: number }) => {
      await api.DELETE("/titles/{id}/paid-by-other/{number}", {
        params: { path: { id: titleId, number } },
        headers: companyHeaders(companyId),
      });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
  });
}
