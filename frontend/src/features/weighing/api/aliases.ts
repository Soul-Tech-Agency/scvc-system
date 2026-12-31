import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import {
  discountAliasKeys,
  participantAliasKeys,
  productAliasKeys,
  scaleReviewKeys,
  ticketKeys,
  type DiscountAliasListParams,
  type ParticipantAliasListParams,
  type ProductAliasListParams,
} from "./keys";

export type ParticipantAlias = components["schemas"]["ParticipantAliasData"];
export type ParticipantAliasPage = components["schemas"]["ParticipantAliasListBody"];
export type ProductAlias = components["schemas"]["ProductAliasData"];
export type ProductAliasPage = components["schemas"]["ProductAliasListBody"];
export type DiscountAlias = components["schemas"]["DiscountAliasData"];
export type DiscountAliasPage = components["schemas"]["DiscountAliasListBody"];
export type ReceivedTickets = components["schemas"]["ReceivedTicketsData"];
export type UpdateParticipantAliasBody = components["schemas"]["UpdateParticipantAliasBody"];
export type UpdateDiscountAliasBody = components["schemas"]["UpdateDiscountAliasBody"];
export type DiscountMark = { moisture: boolean } | { impurity: boolean };
export type UpdateProductAliasBody = components["schemas"]["UpdateProductAliasBody"];

export type { DiscountAliasListParams, ParticipantAliasListParams, ProductAliasListParams };

export async function fetchParticipantAliases(
  params: ParticipantAliasListParams,
  signal?: AbortSignal,
): Promise<ParticipantAliasPage> {
  return dataOf(await api.GET("/participant-aliases", { params: { query: params }, signal }));
}

export async function fetchParticipantAlias(id: string, signal?: AbortSignal): Promise<ParticipantAlias> {
  return dataOf(await api.GET("/participant-aliases/{id}", { params: { path: { id } }, signal })).data;
}

export async function updateParticipantAlias(
  id: string,
  body: UpdateParticipantAliasBody,
): Promise<ParticipantAlias> {
  return dataOf(await api.PATCH("/participant-aliases/{id}", { params: { path: { id } }, body })).data;
}

export async function fetchProductAliases(
  params: ProductAliasListParams,
  signal?: AbortSignal,
): Promise<ProductAliasPage> {
  return dataOf(await api.GET("/product-aliases", { params: { query: params }, signal }));
}

export async function fetchProductAlias(id: string, signal?: AbortSignal): Promise<ProductAlias> {
  return dataOf(await api.GET("/product-aliases/{id}", { params: { path: { id } }, signal })).data;
}

export async function updateProductAlias(id: string, body: UpdateProductAliasBody): Promise<ProductAlias> {
  return dataOf(await api.PATCH("/product-aliases/{id}", { params: { path: { id } }, body })).data;
}

export async function fetchDiscountAliases(
  params: DiscountAliasListParams,
  signal?: AbortSignal,
): Promise<DiscountAliasPage> {
  return dataOf(await api.GET("/discount-aliases", { params: { query: params }, signal }));
}

export async function fetchDiscountAlias(id: string, signal?: AbortSignal): Promise<DiscountAlias> {
  return dataOf(await api.GET("/discount-aliases/{id}", { params: { path: { id } }, signal })).data;
}

export async function updateDiscountAlias(id: string, body: UpdateDiscountAliasBody): Promise<DiscountAlias> {
  return dataOf(await api.PATCH("/discount-aliases/{id}", { params: { path: { id } }, body })).data;
}

export async function fetchReceivedTickets(
  { id, moisture }: DiscountAlias,
  signal?: AbortSignal,
): Promise<ReceivedTickets> {
  return dataOf(
    await api.GET("/discount-aliases/{id}/received-tickets", { params: { path: { id }, query: { moisture } }, signal }),
  ).data;
}

export function participantAliasListQueryOptions(params: ParticipantAliasListParams) {
  return queryOptions({
    queryKey: participantAliasKeys.list(params),
    queryFn: ({ signal }) => fetchParticipantAliases(params, signal),
  });
}

export function participantAliasQueryOptions(id: string) {
  return queryOptions({
    queryKey: participantAliasKeys.detail(id),
    queryFn: ({ signal }) => fetchParticipantAlias(id, signal),
  });
}

export function productAliasListQueryOptions(params: ProductAliasListParams) {
  return queryOptions({
    queryKey: productAliasKeys.list(params),
    queryFn: ({ signal }) => fetchProductAliases(params, signal),
  });
}

export function productAliasQueryOptions(id: string) {
  return queryOptions({
    queryKey: productAliasKeys.detail(id),
    queryFn: ({ signal }) => fetchProductAlias(id, signal),
  });
}

export function discountAliasListQueryOptions(params: DiscountAliasListParams) {
  return queryOptions({
    queryKey: discountAliasKeys.list(params),
    queryFn: ({ signal }) => fetchDiscountAliases(params, signal),
  });
}

export function discountAliasQueryOptions(id: string) {
  return queryOptions({
    queryKey: discountAliasKeys.detail(id),
    queryFn: ({ signal }) => fetchDiscountAlias(id, signal),
  });
}

export function receivedTicketsQueryOptions(alias: DiscountAlias) {
  return queryOptions({
    queryKey: discountAliasKeys.receivedWith(alias.id, alias.moisture),
    queryFn: ({ signal }) => fetchReceivedTickets(alias, signal),
  });
}

export function useParticipantAliases(params: ParticipantAliasListParams) {
  return useQuery({ ...participantAliasListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useProductAliases(params: ProductAliasListParams) {
  return useQuery({ ...productAliasListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useDiscountAliases(params: DiscountAliasListParams) {
  return useQuery({ ...discountAliasListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useReceivedTickets(alias: DiscountAlias, enabled: boolean) {
  return useQuery({ ...receivedTicketsQueryOptions(alias), enabled });
}

export function useReadReceivedTickets() {
  const queryClient = useQueryClient();
  return (alias: DiscountAlias) => queryClient.fetchQuery({ ...receivedTicketsQueryOptions(alias), staleTime: 0 });
}

export function useUpdateParticipantAlias() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateParticipantAliasBody }) =>
      updateParticipantAlias(id, body),
    onSuccess: (alias) => {
      queryClient.setQueryData(participantAliasKeys.detail(alias.id), alias);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: participantAliasKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: ticketKeys.all }),
        queryClient.invalidateQueries({ queryKey: scaleReviewKeys.summary() }),
      ]);
    },
  });
}

export function useUpdateProductAlias() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateProductAliasBody }) =>
      updateProductAlias(id, body),
    onSuccess: (alias) => {
      queryClient.setQueryData(productAliasKeys.detail(alias.id), alias);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: productAliasKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: ticketKeys.all }),
        queryClient.invalidateQueries({ queryKey: scaleReviewKeys.summary() }),
      ]);
    },
  });
}

function withMarks(page: DiscountAliasPage | undefined, id: string, marks: Partial<Pick<DiscountAlias, "moisture" | "impurity">>) {
  return page && { ...page, data: page.data.map((row) => (row.id === id ? { ...row, ...marks } : row)) };
}

export function useUpdateDiscountAlias() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey: discountAliasKeys.all,
    mutationFn: ({ id, body }: { id: string; body: DiscountMark }) => updateDiscountAlias(id, body),
    onMutate: async ({ id, body }) => {
      if ("moisture" in body) void queryClient.cancelQueries({ queryKey: discountAliasKeys.received(id) });
      await queryClient.cancelQueries({ queryKey: discountAliasKeys.lists() });
      queryClient.setQueriesData<DiscountAliasPage>({ queryKey: discountAliasKeys.lists() }, (page) =>
        withMarks(page, id, body),
      );
    },
    onError: (_error, { id, body }) => {
      queryClient.setQueriesData<DiscountAliasPage>({ queryKey: discountAliasKeys.lists() }, (page) =>
        withMarks(page, id, "moisture" in body ? { moisture: !body.moisture } : { impurity: !body.impurity }),
      );
    },
    onSuccess: (alias) => {
      queryClient.setQueryData(discountAliasKeys.detail(alias.id), alias);
      queryClient.setQueriesData<DiscountAliasPage>({ queryKey: discountAliasKeys.lists() }, (page) =>
        page && { ...page, data: page.data.map((row) => (row.id === alias.id ? alias : row)) },
      );
    },
    onSettled: () => {
      if (queryClient.isMutating({ mutationKey: discountAliasKeys.all }) === 1) {
        void queryClient.invalidateQueries({ queryKey: discountAliasKeys.lists() });
      }
    },
  });
}

export function useApplyMarkToReceived() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ alias, count }: { alias: DiscountAlias; count: ReceivedTickets }) =>
      updateDiscountAlias(alias.id, {
        moisture: alias.moisture,
        received_tickets: count.tickets,
        received_with_two_moistures: count.with_two_moistures,
      }),
    onSuccess: (_updated, { alias }) => {
      queryClient.setQueryData(receivedTicketsQueryOptions(alias).queryKey, { tickets: 0, with_two_moistures: 0 });
    },
  });
}
