import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { cardKeys, financeKeys, inCompany, type CardListParams } from "./keys";

export type Card = components["schemas"]["CardData"];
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

export async function fetchCard(id: string, signal?: AbortSignal): Promise<Card> {
  return dataOf(await api.GET("/cards/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerCard(body: RegisterCardBody): Promise<Card> {
  return dataOf(await api.POST("/cards", { body })).data;
}

export async function updateCard(id: string, body: UpdateCardBody): Promise<Card> {
  return dataOf(await api.PATCH("/cards/{id}", { params: { path: { id } }, body })).data;
}

export async function removeCard(id: string): Promise<void> {
  await api.DELETE("/cards/{id}", { params: { path: { id } } });
}

export function cardQueryOptions(id: string) {
  return queryOptions({
    queryKey: cardKeys.detail(id),
    queryFn: ({ signal }) => fetchCard(id, signal),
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

export function useCard(id: string) {
  return useQuery(cardQueryOptions(id));
}

export function useRegisterCard() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerCard,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: cardKeys.all }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUpdateCard(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateCardBody) => updateCard(id, body),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveCard() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeCard,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: cardKeys.lists() }),
  });
}
