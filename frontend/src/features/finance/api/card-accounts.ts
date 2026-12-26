import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { cardAccountKeys } from "./keys";

export type CardAccountsPreview = components["schemas"]["CardAccountsPreviewData"];
export type CardAccountPreview = components["schemas"]["CardAccountPreviewData"];
export type CardAccountConversion = components["schemas"]["CardAccountConversionData"];
export type CardAccountBill = components["schemas"]["CardAccountBillData"];
export type CardAccountPayment = components["schemas"]["CardAccountPaymentData"];
export type UndecidedMovement = components["schemas"]["CardAccountUndecidedData"];
export type CardAccountAnswer = components["schemas"]["CardAccountAnswerBody"];

async function fetchPreview(
  cards: CardAccountAnswer[],
  companyId: string | undefined,
  signal?: AbortSignal,
): Promise<CardAccountsPreview> {
  return dataOf(
    await api.POST("/card-accounts/preview", {
      body: cards.length > 0 ? { cards } : {},
      headers: companyHeaders(companyId),
      signal,
    }),
  ).data;
}

export function useCardAccountsPreview(companyId: string | undefined) {
  return useQuery({
    queryKey: cardAccountKeys.preview(companyId),
    queryFn: ({ signal }) => fetchPreview([], companyId, signal),
  });
}

export function useCalculateCardAccount(companyId: string | undefined) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (answer: CardAccountAnswer) => fetchPreview([answer], companyId),
    onSuccess: (preview) => queryClient.setQueryData(cardAccountKeys.preview(companyId), preview),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
