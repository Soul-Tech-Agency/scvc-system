import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { invoiceKeys } from "@/lib/records/invoices";
import { movementKeys } from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";

import {
  commissionKeys,
  contractKeys,
  purchaseKeys,
  purchaseWithholdingKeys,
  titleKeys,
  type PurchaseListParams,
} from "./keys";

export type Purchase = components["schemas"]["PurchaseData"];
export type PurchaseItem = components["schemas"]["PurchaseItemData"];
export type PurchasePage = components["schemas"]["PurchaseListBody"];
export type RegisterPurchaseBody = components["schemas"]["RegisterPurchaseBody"];
export type UpdatePurchaseBody = components["schemas"]["UpdatePurchaseBody"];
export type PurchaseDraft = components["schemas"]["PurchaseDraftData"];

export const LATEST_DELIVERIES = 10;

export const PENDING_PURCHASES_PARAMS: PurchaseListParams = { status: "pending", page: 1, per_page: 1 };

export async function fetchPurchases(params: PurchaseListParams, signal?: AbortSignal): Promise<PurchasePage> {
  return dataOf(await api.GET("/purchases", { params: { query: params }, signal }));
}

export async function fetchPurchase(id: string, signal?: AbortSignal): Promise<Purchase> {
  return dataOf(await api.GET("/purchases/{id}", { params: { path: { id } }, signal })).data;
}

export const REGISTER_PURCHASE_PATH = "/purchases";

export async function registerPurchase(
  body: RegisterPurchaseBody,
  key: string,
  companyId?: string,
): Promise<{ purchase: Purchase; alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_PURCHASE_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { purchase: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export async function updatePurchase(id: string, body: UpdatePurchaseBody): Promise<Purchase> {
  return dataOf(await api.PATCH("/purchases/{id}", { params: { path: { id } }, body })).data;
}

export function purchaseListQueryOptions(params: PurchaseListParams) {
  return queryOptions({
    queryKey: purchaseKeys.list(params),
    queryFn: ({ signal }) => fetchPurchases(params, signal),
  });
}

export function purchaseQueryOptions(id: string) {
  return queryOptions({
    queryKey: purchaseKeys.detail(id),
    queryFn: ({ signal }) => fetchPurchase(id, signal),
  });
}

export function purchaseDraftQueryOptions(noteId: string) {
  return queryOptions({
    queryKey: ["purchase-draft-of-note", noteId] as const,
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/invoices/{id}/purchase-draft", { params: { path: { id: noteId } }, signal })).data,
  });
}

export function usePurchases(params: PurchaseListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...purchaseListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function usePendingPurchaseCount({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: [...purchaseKeys.list(PENDING_PURCHASES_PARAMS), "count"] as const,
    queryFn: async ({ signal }) => (await fetchPurchases(PENDING_PURCHASES_PARAMS, signal)).meta.total,
    enabled,
  });
}

function refreshAfterPurchase(queryClient: ReturnType<typeof useQueryClient>) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: purchaseKeys.all }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
    queryClient.invalidateQueries({ queryKey: contractKeys.all }),
    queryClient.invalidateQueries({ queryKey: commissionKeys.all }),
    queryClient.invalidateQueries({ queryKey: purchaseWithholdingKeys.all }),
    queryClient.invalidateQueries({ queryKey: movementKeys.all }),
    queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
    queryClient.invalidateQueries({ queryKey: invoiceKeys.all }),
  ]);
}

export function useRegisterPurchase() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_PURCHASE_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterPurchaseBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerPurchase(body, key, companyId), answerLost)),
    onSuccess: ({ purchase, alreadySaved }) => {
      if (!alreadySaved) queryClient.setQueryData(purchaseKeys.detail(purchase.id), purchase);
      return refreshAfterPurchase(queryClient);
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshAfterPurchase(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useUpdatePurchase(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdatePurchaseBody) => updatePurchase(id, body),
    onSuccess: () => refreshAfterPurchase(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
