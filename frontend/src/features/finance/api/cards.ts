import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { isLostAnswer, refuseUnexpectedRepeat, useRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import { cardKeys, financeKeys, inCompany, type CardListParams } from "./keys";

export type Card = components["schemas"]["CardData"];
export type CreditCard = Card & { credit: components["schemas"]["CreditData"] };
export type CardPage = components["schemas"]["CardListBody"];
export type RegisterCardBody = components["schemas"]["RegisterCardBody"];
export type UpdateCardBody = components["schemas"]["UpdateCardBody"];

const ALL_CARDS_PARAMS: CardListParams = { page: 1, per_page: 100 };

export async function fetchCards(
  params: CardListParams,
  signal?: AbortSignal,
  companyId?: string,
): Promise<CardPage> {
  return dataOf(await api.GET("/cards", { params: { query: params }, signal, headers: companyHeaders(companyId) }));
}

export async function fetchCard(id: string, signal?: AbortSignal, companyId?: string): Promise<Card> {
  return dataOf(
    await api.GET("/cards/{id}", { params: { path: { id } }, signal, headers: companyHeaders(companyId) }),
  ).data;
}

export const REGISTER_CARD_PATH = "/cards";

export async function registerCard(body: RegisterCardBody, key: string, companyId?: string) {
  const result = await api.POST(REGISTER_CARD_PATH, {
    body,
    headers: { ...companyHeaders(companyId), "Idempotency-Key": key },
  });
  const status: number = result.response.status;
  return { card: dataOf(result).data, alreadySaved: status === 200 };
}

export async function updateCard(id: string, body: UpdateCardBody, companyId?: string): Promise<Card> {
  const result = await api.PATCH("/cards/{id}", {
    params: { path: { id } },
    body,
    headers: companyHeaders(companyId),
  });
  return dataOf(result).data;
}

export type RemoveCardInput = { id: string; confirmClosedMonths?: boolean };

export async function removeCard({ id, confirmClosedMonths }: RemoveCardInput, companyId?: string): Promise<void> {
  const query = confirmClosedMonths ? { confirm_closed_months: true } : {};
  await api.DELETE("/cards/{id}", { params: { path: { id }, query }, headers: companyHeaders(companyId) });
}

export function cardQueryOptions(id: string, companyId?: string) {
  return queryOptions({
    queryKey: inCompany(cardKeys.detail(id), companyId),
    queryFn: ({ signal }) => fetchCard(id, signal, companyId),
  });
}

export function useCards({ enabled = true, companyId }: { enabled?: boolean; companyId?: string } = {}) {
  return useQuery({
    queryKey: inCompany(cardKeys.list(ALL_CARDS_PARAMS), companyId),
    queryFn: ({ signal }) => fetchCards(ALL_CARDS_PARAMS, signal, companyId),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useCard(id: string, { enabled = true, companyId }: { enabled?: boolean; companyId?: string } = {}) {
  return useQuery({ ...cardQueryOptions(id, companyId), enabled });
}

export function useRegisterCard() {
  const queryClient = useQueryClient();
  const companyId = useCompanyWhileOpen(true) ?? undefined;
  const key = useRegisterKeys(REGISTER_CARD_PATH)(undefined, companyId);
  const mutation = useMutation({
    mutationFn: ({ body, answerLost }: { body: RegisterCardBody; answerLost: boolean }) =>
      key.send(async (value) => refuseUnexpectedRepeat(await registerCard(body, value, companyId), answerLost)),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
    onError: (error) => {
      if (isLostAnswer(error)) void queryClient.invalidateQueries({ queryKey: financeKeys.all });
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
  return { ...mutation, renewKey: key.renew };
}

export function useUpdateCard(id: string) {
  const queryClient = useQueryClient();
  const companyId = useCompanyWhileOpen(true) ?? undefined;
  return useMutation({
    mutationFn: (body: UpdateCardBody) => updateCard(id, body, companyId),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveCard(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: RemoveCardInput) => removeCard(input, companyId),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: cardKeys.lists() }),
  });
}
