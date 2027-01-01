import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey, useRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { invoiceKeys } from "@/lib/records/invoices";
import { movementKeys } from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";

import {
  cardBillKeys,
  cardKeys,
  financeAccountKeys,
  freightKeys,
  inputPurchaseKeys,
  titleKeys,
  transactionKeys,
  type InputPurchaseListParams,
} from "./keys";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";

export type InputPurchase = components["schemas"]["InputPurchaseData"];
export type InputPurchaseItem = components["schemas"]["InputPurchaseItemData"];
export type InputPurchasePage = components["schemas"]["InputPurchaseListBody"];
export type InputPurchaseDraft = components["schemas"]["InputPurchaseDraftData"];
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

export const REGISTER_INPUT_PURCHASE_PATH = "/input-purchases";

export async function registerInputPurchase(
  body: RegisterInputPurchaseBody,
  key: string,
  companyId?: string,
): Promise<{ purchase: InputPurchase; alreadySaved: boolean }> {
  const result = await api.POST(REGISTER_INPUT_PURCHASE_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { purchase: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export async function undoInputPurchase(
  id: string,
  body: components["schemas"]["UndoInputPurchaseBody"],
): Promise<InputPurchase> {
  return dataOf(await api.POST("/input-purchases/{id}/undo", { params: { path: { id } }, body })).data;
}

export const RECEIVE_INPUT_PATH = "/input-purchases/{id}/receipts";

export type ReceiveInputBody = components["schemas"]["RegisterInputReceiptBody"];

export async function receiveInput(
  purchaseId: string,
  body: ReceiveInputBody,
  key: string,
  companyId?: string,
): Promise<{ purchase: InputPurchase; alreadySaved: boolean }> {
  const result = await api.POST(RECEIVE_INPUT_PATH, {
    body,
    params: { path: { id: purchaseId }, header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { purchase: dataOf(result).data, alreadySaved: result.response.status === 200 };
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

export function inputPurchaseDraftQueryOptions(noteId: string) {
  return queryOptions({
    queryKey: ["input-purchase-draft-of-note", noteId] as const,
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/invoices/{id}/input-purchase-draft", { params: { path: { id: noteId } }, signal })).data,
  });
}

export function alikeInputPurchasesQueryOptions(supplierId: string | null, categoryId: string | null) {
  const params = { supplier_id: supplierId ?? undefined, category_id: categoryId ?? undefined };
  return queryOptions({
    queryKey: [...inputPurchaseKeys.lists(), "alike", params] as const,
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/input-purchases/alike", { params: { query: params }, signal })).data,
  });
}

export function useInputPurchases(params: InputPurchaseListParams) {
  return useQuery({ ...inputPurchaseListQueryOptions(params), placeholderData: keepPreviousData });
}

export const PENDING_DELIVERY_PARAMS: InputPurchaseListParams = { pending_delivery: true, page: 1, per_page: 1 };

export function usePendingDeliveryCount({ enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: [...inputPurchaseKeys.list(PENDING_DELIVERY_PARAMS), "count"] as const,
    queryFn: async ({ signal }) => (await fetchInputPurchases(PENDING_DELIVERY_PARAMS, signal)).meta.total,
    enabled,
  });
}

function refreshAfterInputPurchase(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: inputPurchaseKeys.lists() }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
    queryClient.invalidateQueries({ queryKey: freightKeys.all }),
    queryClient.invalidateQueries({ queryKey: transactionKeys.all }),
    queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
    queryClient.invalidateQueries({ queryKey: movementKeys.all }),
    queryClient.invalidateQueries({ queryKey: cardKeys.all }),
    queryClient.invalidateQueries({ queryKey: cardBillKeys.all }),
    queryClient.invalidateQueries({ queryKey: invoiceKeys.all }),
  ]);
}

export function useRegisterInputPurchase() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_INPUT_PURCHASE_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterInputPurchaseBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerInputPurchase(body, key, companyId), answerLost)),
    onSuccess: ({ purchase, alreadySaved }) => {
      if (!alreadySaved) queryClient.setQueryData(inputPurchaseKeys.detail(purchase.id), purchase);
      return refreshAfterInputPurchase(queryClient);
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshAfterInputPurchase(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useUndoInputPurchase() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, version, reason }: { id: string; version: number; reason: string }) =>
      undoInputPurchase(id, { version, reason }),
    onSuccess: (purchase) => {
      queryClient.setQueryData(inputPurchaseKeys.detail(purchase.id), purchase);
      return refreshAfterInputPurchase(queryClient);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useReceiveInput() {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(RECEIVE_INPUT_PATH);
  return useMutation({
    mutationFn: ({
      purchaseId,
      answerLost,
      ...body
    }: ReceiveInputBody & { purchaseId: string; answerLost?: boolean }) => {
      const { companyId, send } = keyOf(purchaseId);
      return send(
        async (key, version) =>
          refuseUnexpectedRepeat(
            await receiveInput(purchaseId, { ...body, version: Number(version) }, key, companyId),
            answerLost,
          ),
        String(body.version),
      );
    },
    onSuccess: ({ purchase }) => {
      queryClient.setQueryData(inputPurchaseKeys.detail(purchase.id), purchase);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: inputPurchaseKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: movementKeys.all }),
        queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
      ]);
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void queryClient.invalidateQueries({ queryKey: inputPurchaseKeys.all });
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export type CloseInputRestBody = components["schemas"]["CloseInputRestBody"];
export type ReopenInputRestBody = components["schemas"]["ReopenInputRestBody"];

export async function closeInputRest(id: string, body: CloseInputRestBody): Promise<InputPurchase> {
  return dataOf(await api.POST("/input-purchases/{id}/closings", { params: { path: { id } }, body })).data;
}

export async function reopenInputRest(
  id: string,
  closingId: string,
  body: ReopenInputRestBody,
): Promise<InputPurchase> {
  const params = { path: { id, closing_id: closingId } };
  return dataOf(await api.POST("/input-purchases/{id}/closings/{closing_id}/reopen", { params, body })).data;
}

function useInputRestMutation<TInput>(send: (input: TInput) => Promise<InputPurchase>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: send,
    onSuccess: (purchase) => {
      queryClient.setQueryData(inputPurchaseKeys.detail(purchase.id), purchase);
      return queryClient.invalidateQueries({ queryKey: inputPurchaseKeys.lists() });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useCloseInputRest() {
  return useInputRestMutation(({ id, ...body }: CloseInputRestBody & { id: string }) => closeInputRest(id, body));
}

export function useReopenInputRest() {
  return useInputRestMutation(
    ({ id, closingId, ...body }: ReopenInputRestBody & { id: string; closingId: string }) =>
      reopenInputRest(id, closingId, body),
  );
}
