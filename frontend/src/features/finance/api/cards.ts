import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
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

export async function registerCard(body: RegisterCardBody, companyId?: string): Promise<Card> {
  return dataOf(await api.POST("/cards", { body, headers: companyHeaders(companyId) })).data;
}

export async function updateCard(id: string, body: UpdateCardBody, companyId?: string): Promise<Card> {
  const result = await api.PATCH("/cards/{id}", {
    params: { path: { id } },
    body,
    headers: companyHeaders(companyId),
  });
  return dataOf(result).data;
}

export async function removeCard(id: string, companyId?: string): Promise<void> {
  await api.DELETE("/cards/{id}", { params: { path: { id } }, headers: companyHeaders(companyId) });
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
  return useMutation({
    mutationFn: (body: RegisterCardBody) => registerCard(body, companyId),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: financeKeys.all }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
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
    mutationFn: (id: string) => removeCard(id, companyId),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: cardKeys.lists() }),
  });
}
