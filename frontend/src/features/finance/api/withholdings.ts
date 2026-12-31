import {
  keepPreviousData,
  queryOptions,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { taxMonthNotice, type TaxMonth, type TaxMonthNotice } from "../lib/withholdings";
import { useClosedMonths } from "../period-close/api/period-close";
import {
  producerWithholdingKeys,
  purchaseWithholdingKeys,
  titleKeys,
  waitingForNoteKeys,
  withholdingGuideKeys,
  withholdingTaxKeys,
  type GuidesWaitingForNoteParams,
  type PurchaseWithholdingListParams,
  type WithholdingGuideListParams,
  type WithholdingTaxListParams,
} from "./keys";

export type WithholdingTax = components["schemas"]["WithholdingTaxData"];
export type WithholdingTaxPage = components["schemas"]["WithholdingTaxListBody"];
export type RegisterWithholdingTaxBody = components["schemas"]["RegisterWithholdingTaxBody"];
export type UpdateWithholdingTaxBody = components["schemas"]["UpdateWithholdingTaxBody"];
export type WithholdingTaxUpdate = components["schemas"]["WithholdingTaxUpdateBody"];
export type WithheldAmount = components["schemas"]["WithheldAmountData"];
export type WithheldAmountPage = components["schemas"]["WithheldAmountListBody"];
export type WithheldTotal = components["schemas"]["WithheldTotalData"];
export type WithholdingGuide = components["schemas"]["WithholdingGuideData"];
export type WithholdingGuideTotals = components["schemas"]["WithholdingGuideListMeta"];
export type GuideWaitingForNote = components["schemas"]["GuideWaitingForNoteData"];
export type PurchaseWaitingForNote = components["schemas"]["PurchaseWaitingForNoteData"];
export type ProducerWithholdings = components["schemas"]["ProducerWithholdingsData"];
export type ProducerWithholdingTax = components["schemas"]["ProducerWithholdingTaxData"];
export type UpdateProducerWithholdingsBody = components["schemas"]["UpdateProducerWithholdingsBody"];

export const WITHHOLDING_TAX_PAGE_SIZE = 100;

export const ALL_WITHHOLDING_TAXES_PARAMS: WithholdingTaxListParams = {
  page: 1,
  per_page: WITHHOLDING_TAX_PAGE_SIZE,
};

export async function fetchWithholdingTaxes(
  params: WithholdingTaxListParams,
  signal?: AbortSignal,
): Promise<WithholdingTaxPage> {
  return dataOf(await api.GET("/withholding-taxes", { params: { query: params }, signal }));
}

export async function fetchWithholdingTax(id: string, signal?: AbortSignal): Promise<WithholdingTax> {
  return dataOf(await api.GET("/withholding-taxes/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerWithholdingTax(body: RegisterWithholdingTaxBody): Promise<WithholdingTax> {
  return dataOf(await api.POST("/withholding-taxes", { body })).data;
}

export async function updateWithholdingTax(id: string, body: UpdateWithholdingTaxBody): Promise<WithholdingTaxUpdate> {
  return dataOf(await api.PATCH("/withholding-taxes/{id}", { params: { path: { id } }, body }));
}

export async function removeWithholdingTax(id: string, reason: string): Promise<WithholdingTax> {
  return dataOf(await api.DELETE("/withholding-taxes/{id}", { params: { path: { id } }, body: { reason } })).data;
}

export async function fetchPurchaseWithholdings(
  params: PurchaseWithholdingListParams,
  signal?: AbortSignal,
): Promise<WithheldAmountPage> {
  return dataOf(await api.GET("/purchase-withholdings", { params: { query: params }, signal }));
}

export async function fetchProducerWithholdings(
  producerId: string,
  signal?: AbortSignal,
): Promise<ProducerWithholdings> {
  const result = await api.GET("/producer-withholdings/{producer_id}", {
    params: { path: { producer_id: producerId } },
    signal,
  });
  return dataOf(result).data;
}

export async function updateProducerWithholdings(
  producerId: string,
  body: UpdateProducerWithholdingsBody,
): Promise<ProducerWithholdings> {
  const result = await api.PATCH("/producer-withholdings/{producer_id}", {
    params: { path: { producer_id: producerId } },
    body,
  });
  return dataOf(result).data;
}

export function withholdingTaxListQueryOptions(params: WithholdingTaxListParams = ALL_WITHHOLDING_TAXES_PARAMS) {
  return queryOptions({
    queryKey: withholdingTaxKeys.list(params),
    queryFn: ({ signal }) => fetchWithholdingTaxes(params, signal),
  });
}

export function withholdingTaxQueryOptions(id: string) {
  return queryOptions({
    queryKey: withholdingTaxKeys.detail(id),
    queryFn: ({ signal }) => fetchWithholdingTax(id, signal),
  });
}

export function purchaseWithholdingListQueryOptions(params: PurchaseWithholdingListParams) {
  return queryOptions({
    queryKey: purchaseWithholdingKeys.list(params),
    queryFn: ({ signal }) => fetchPurchaseWithholdings(params, signal),
  });
}

export function producerWithholdingsQueryOptions(producerId: string) {
  return queryOptions({
    queryKey: producerWithholdingKeys.detail(producerId),
    queryFn: ({ signal }) => fetchProducerWithholdings(producerId, signal),
  });
}

export function useWithholdingTaxes(
  params: WithholdingTaxListParams = ALL_WITHHOLDING_TAXES_PARAMS,
  { enabled = true }: { enabled?: boolean } = {},
) {
  return useQuery({ ...withholdingTaxListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function useWithholdingTax(id: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...withholdingTaxQueryOptions(id), enabled });
}

export function usePurchaseWithholdings(
  params: PurchaseWithholdingListParams,
  { enabled = true }: { enabled?: boolean } = {},
) {
  return useQuery({ ...purchaseWithholdingListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function useWithholdingGuides(params: WithholdingGuideListParams) {
  return useQuery({
    queryKey: withholdingGuideKeys.list(params),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/purchase-withholdings/guides", { params: { query: params }, signal })),
    placeholderData: keepPreviousData,
  });
}

export function useGuidesWaitingForNote(params: GuidesWaitingForNoteParams) {
  return useQuery({
    queryKey: waitingForNoteKeys.guides(params),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/purchase-withholdings/waiting-for-note", { params: { query: params }, signal })),
    placeholderData: keepPreviousData,
    staleTime: 0,
  });
}

export function usePurchasesWaitingForNote(titleId: string) {
  return useInfiniteQuery({
    queryKey: waitingForNoteKeys.purchases(titleId),
    queryFn: async ({ signal, pageParam }) =>
      dataOf(
        await api.GET("/purchase-withholdings/waiting-for-note/purchases", {
          params: { query: { title_id: titleId, page: pageParam, per_page: 20 } },
          signal,
        }),
      ),
    initialPageParam: 1,
    getNextPageParam: ({ meta }) => (meta.page * meta.per_page < meta.total ? meta.page + 1 : undefined),
    staleTime: 0,
  });
}

export function useTaxMonthNotices(sources: readonly TaxMonth[]): (source: TaxMonth) => TaxMonthNotice | null {
  const monthsOf = (source: TaxMonth) => [source.competence, source.competence_pending ?? source.competence];
  const isClosed = useClosedMonths(
    sources.filter((source) => source.competence_pending_reason === "held_period_closed").flatMap(monthsOf),
  );
  return (source) => {
    const closed = monthsOf(source).map(isClosed);
    return taxMonthNotice(source, closed.includes(true) || (closed.includes(undefined) ? undefined : false));
  };
}

export function useProducerWithholdings(producerId: string | null, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    ...producerWithholdingsQueryOptions(producerId ?? ""),
    enabled: enabled && producerId !== null,
  });
}

function refreshTaxes(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: withholdingTaxKeys.lists() }),
    queryClient.invalidateQueries({ queryKey: producerWithholdingKeys.all }),
    queryClient.invalidateQueries({ queryKey: purchaseWithholdingKeys.all }),
  ]);
}

export function useRegisterWithholdingTax() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerWithholdingTax,
    onSuccess: (tax) => {
      queryClient.setQueryData(withholdingTaxKeys.detail(tax.id), tax);
      return refreshTaxes(queryClient);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUpdateWithholdingTax() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateWithholdingTaxBody }) => updateWithholdingTax(id, body),
    onSuccess: ({ data: tax }, { body }) => {
      queryClient.setQueryData(withholdingTaxKeys.detail(tax.id), tax);
      const redone = body.due_day != null || body.due_day_adjustment != null;
      return Promise.all([
        refreshTaxes(queryClient),
        redone ? queryClient.invalidateQueries({ queryKey: titleKeys.all }) : undefined,
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUpdateProducerWithholdings(producerId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateProducerWithholdingsBody) => updateProducerWithholdings(producerId, body),
    onSuccess: (data) => {
      queryClient.setQueryData(producerWithholdingKeys.detail(producerId), data);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveWithholdingTax() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) => removeWithholdingTax(id, reason),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshTaxes(queryClient),
  });
}
