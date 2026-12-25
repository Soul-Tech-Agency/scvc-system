import { keepPreviousData, queryOptions, useQuery } from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { cardBillKeys, inCompany, type CardBillListParams } from "./keys";

export type CardBill = components["schemas"]["CardBillData"];
export type CardBillDetail = components["schemas"]["CardBillDetailData"];
export type CardBillLine = components["schemas"]["CardBillLineData"];
export type CardBillPayment = components["schemas"]["CardBillPaymentData"];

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
