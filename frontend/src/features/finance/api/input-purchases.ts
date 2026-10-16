import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { movementKeys } from "@/lib/records/movements";

import {
  categoryReportKeys,
  financeAccountKeys,
  inputPurchaseKeys,
  titleKeys,
  transactionKeys,
  type InputPurchaseListParams,
} from "./keys";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";

export type InputPurchase = components["schemas"]["InputPurchaseData"];
export type InputPurchaseItem = components["schemas"]["InputPurchaseItemData"];
export type InputPurchasePage = components["schemas"]["InputPurchaseListBody"];
export type RegisterInputPurchaseBody = components["schemas"]["RegisterInputPurchaseBody"];

export async function fetchInputPurchases(
  params: InputPurchaseListParams,
  signal?: AbortSignal,
): Promise<InputPurchasePage> {
  return dataOf(await api.GET("/input-purchases", { params: { query: params }, signal }));
}

export async function fetchInputPurchase(id: string, signal?: AbortSignal): Promise<InputPurchase> {
  const result = await api.GET("/input-purchases/{id}", { params: { path: { id } }, signal });
  return dataOf(result).data;
}

export async function registerInputPurchase(body: RegisterInputPurchaseBody): Promise<InputPurchase> {
  return dataOf(await api.POST("/input-purchases", { body })).data;
}

export function inputPurchaseListQueryOptions(params: InputPurchaseListParams) {
  return queryOptions({
    queryKey: inputPurchaseKeys.list(params),
    queryFn: ({ signal }) => fetchInputPurchases(params, signal),
  });
}

export function inputPurchaseQueryOptions(id: string) {
  return queryOptions({
    queryKey: inputPurchaseKeys.detail(id),
    queryFn: ({ signal }) => fetchInputPurchase(id, signal),
  });
}

export function useInputPurchases(params: InputPurchaseListParams) {
  return useQuery({ ...inputPurchaseListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useRegisterInputPurchase() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerInputPurchase,
    onSuccess: (purchase) => {
      queryClient.setQueryData(inputPurchaseKeys.detail(purchase.id), purchase);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: inputPurchaseKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: titleKeys.all }),
        queryClient.invalidateQueries({ queryKey: categoryReportKeys.all }),
        queryClient.invalidateQueries({ queryKey: transactionKeys.all }),
        queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
        queryClient.invalidateQueries({ queryKey: movementKeys.all }),
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
