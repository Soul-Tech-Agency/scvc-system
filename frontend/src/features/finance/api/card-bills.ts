import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { isLostAnswer, refuseUnexpectedRepeat, useRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import { cardBillKeys, financeKeys, inCompany, type CardBillListParams, type CardPurchaseParams } from "./keys";

export type CardBill = components["schemas"]["CardBillData"];
export type CardBillDetail = components["schemas"]["CardBillDetailData"];
export type CardBillLine = components["schemas"]["CardBillLineData"];
export type CardBillCarry = components["schemas"]["CardBillCarryData"];
export type PayCardBillBody = components["schemas"]["PayCardBillBody"];
export type CardBillPayment = components["schemas"]["CardBillPaymentData"];

export const PAY_CARD_BILL_PATH = "/card-bills/{id}/payments";

export async function fetchCardBills(
  cardId: string,
  params: CardBillListParams,
  signal?: AbortSignal,
  companyId?: string,
) {
  return dataOf(
    await api.GET("/cards/{id}/bills", {
      params: { path: { id: cardId }, query: params },
      signal,
      headers: companyHeaders(companyId),
    }),
  );
}

export async function fetchCardBill(id: string, signal?: AbortSignal, companyId?: string): Promise<CardBillDetail> {
  return dataOf(
    await api.GET("/card-bills/{id}", { params: { path: { id } }, signal, headers: companyHeaders(companyId) }),
  ).data;
}

export function useCardBills(cardId: string, params: CardBillListParams, companyId?: string) {
  return useQuery({
    queryKey: inCompany(cardBillKeys.ofCard(cardId, params), companyId),
    queryFn: ({ signal }) => fetchCardBills(cardId, params, signal, companyId),
    placeholderData: keepPreviousData,
  });
}

export function cardBillQueryOptions(id: string, companyId?: string) {
  return queryOptions({
    queryKey: inCompany(cardBillKeys.detail(id), companyId),
    queryFn: ({ signal }) => fetchCardBill(id, signal, companyId),
  });
}

export function useCardBill(id: string, companyId?: string) {
  return useQuery(cardBillQueryOptions(id, companyId));
}

export function printedTotal(bill: CardBill): number {
  return bill.total - bill.credit_in;
}

export async function payCardBill(id: string, body: PayCardBillBody, key: string, companyId?: string) {
  const result = await api.POST(PAY_CARD_BILL_PATH, {
    params: { path: { id } },
    body,
    headers: { ...companyHeaders(companyId), "Idempotency-Key": key },
  });
  const status: number = result.response.status;
  return { payment: dataOf(result).data, alreadySaved: status === 200 };
}

export async function undoCardBillPayment(id: string, companyId?: string): Promise<void> {
  await api.DELETE("/card-bill-payments/{id}", { params: { path: { id } }, headers: companyHeaders(companyId) });
}

export function usePayCardBill() {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(PAY_CARD_BILL_PATH);
  return useMutation({
    mutationFn: ({
      billId,
      companyId,
      answerLost,
      body,
    }: {
      billId: string;
      companyId?: string;
      answerLost: boolean;
      body: PayCardBillBody;
    }) => {
      const key = keyOf(billId, companyId);
      return key.send(async (value) =>
        refuseUnexpectedRepeat(await payCardBill(billId, body, value, key.companyId), answerLost),
      );
    },
    onSuccess: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
    onError: (error) => {
      if (isLostAnswer(error)) void queryClient.invalidateQueries({ queryKey: financeKeys.all });
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useUndoCardBillPayment(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => undoCardBillPayment(id, companyId),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
  });
}

export function useCardPurchaseBills(cardId: string, params: CardPurchaseParams, companyId?: string) {
  return useQuery({
    queryKey: inCompany(cardBillKeys.ofPurchase(cardId, params), companyId),
    queryFn: async ({ signal }) =>
      dataOf(
        await api.GET("/cards/{id}/purchase-bills", {
          params: { path: { id: cardId }, query: params },
          signal,
          headers: companyHeaders(companyId),
        }),
      ).data,
    retry: false,
  });
}
