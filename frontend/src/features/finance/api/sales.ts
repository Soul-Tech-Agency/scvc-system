import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { canSplitSale } from "../lib/sale-split";
import {
  commissionKeys,
  companyWithdrawalKeys,
  contractKeys,
  fixationKeys,
  saleKeys,
  titleKeys,
  type SaleListParams,
} from "./keys";

export type Sale = components["schemas"]["SaleData"];
export type SaleItem = components["schemas"]["SaleItemData"];
export type SalePage = components["schemas"]["SaleListBody"];
export type UpdateSaleBody = components["schemas"]["UpdateSaleBody"];
export type CancelSaleBody = components["schemas"]["CancelSaleBody"];
export type SaleAllocation = components["schemas"]["SaleAllocationData"];
export type SetSaleAllocationsBody = components["schemas"]["SetSaleAllocationsBody"];
export type AllocationSuggestion = components["schemas"]["AllocationSuggestionData"];
export type SplitCandidate = components["schemas"]["SuggestionCandidateData"];

export const PENDING_SALES_PARAMS: SaleListParams = { status: "pending", page: 1, per_page: 1 };

export async function fetchSales(params: SaleListParams, signal?: AbortSignal): Promise<SalePage> {
  return dataOf(await api.GET("/sales", { params: { query: params }, signal }));
}

export async function fetchSale(id: string, signal?: AbortSignal): Promise<Sale> {
  return dataOf(await api.GET("/sales/{id}", { params: { path: { id } }, signal })).data;
}

export async function updateSale(id: string, body: UpdateSaleBody): Promise<Sale> {
  return dataOf(await api.PATCH("/sales/{id}", { params: { path: { id } }, body })).data;
}

export async function setSaleAllocations(id: string, body: SetSaleAllocationsBody): Promise<Sale> {
  return dataOf(await api.PUT("/sales/{id}/allocations", { params: { path: { id } }, body })).data;
}

export async function fetchAllocationSuggestion(id: string, signal?: AbortSignal): Promise<AllocationSuggestion> {
  return dataOf(await api.GET("/sales/{id}/allocation-suggestion", { params: { path: { id } }, signal })).data;
}

export async function cancelSale(id: string, answer?: CancelSaleBody): Promise<Sale> {
  return dataOf(await api.POST("/sales/{id}/cancel", { params: { path: { id } }, body: answer })).data;
}

export function saleListQueryOptions(params: SaleListParams) {
  return queryOptions({
    queryKey: saleKeys.list(params),
    queryFn: ({ signal }) => fetchSales(params, signal),
  });
}

export function saleQueryOptions(id: string) {
  return queryOptions({
    queryKey: saleKeys.detail(id),
    queryFn: ({ signal }) => fetchSale(id, signal),
  });
}

export function useAllocationSuggestion(id: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: [...saleKeys.detail(id), "allocation-suggestion"] as const,
    queryFn: ({ signal }) => fetchAllocationSuggestion(id, signal),
    enabled,
  });
}

export function useSales(params: SaleListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...saleListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

const SEARCHED_PAGE = 100;
const SEARCHED_PAGES = 5;
export const SEARCHED_SALES = SEARCHED_PAGE * SEARCHED_PAGES;

async function fetchSplittableSales(params: SaleListParams, count: number, signal: AbortSignal) {
  const rows: Sale[] = [];
  for (let page = 1; ; page += 1) {
    const { data, meta } = await fetchSales({ ...params, page, per_page: SEARCHED_PAGE }, signal);
    rows.push(...data.filter(canSplitSale));
    const last = data.length === 0 || page * SEARCHED_PAGE >= meta.total;
    if (last || rows.length >= count || page === SEARCHED_PAGES) {
      return { rows: rows.slice(0, count), more: !last || rows.length > count };
    }
  }
}

export function useSplittableSales(params: SaleListParams, count: number) {
  return useQuery({
    queryKey: [...saleKeys.list(params), "splittable", count] as const,
    queryFn: ({ signal }) => fetchSplittableSales(params, count, signal),
  });
}

export function usePendingSaleCount({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: [...saleKeys.list(PENDING_SALES_PARAMS), "count"] as const,
    queryFn: async ({ signal }) => (await fetchSales(PENDING_SALES_PARAMS, signal)).meta.total,
    enabled,
  });
}

function refreshAfterSale(queryClient: ReturnType<typeof useQueryClient>) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: saleKeys.all }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
    queryClient.invalidateQueries({ queryKey: contractKeys.all }),
    queryClient.invalidateQueries({ queryKey: commissionKeys.all }),
    queryClient.invalidateQueries({ queryKey: fixationKeys.all }),
  ]);
}

export function useUpdateSale(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateSaleBody) => updateSale(id, body),
    onSuccess: () => refreshAfterSale(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useSetSaleAllocations(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: SetSaleAllocationsBody) => setSaleAllocations(id, body),
    onSuccess: () => refreshAfterSale(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useCancelSale() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, answer }: { id: string; answer?: CancelSaleBody }) => cancelSale(id, answer),
    onSuccess: () =>
      Promise.all([
        refreshAfterSale(queryClient),
        queryClient.invalidateQueries({ queryKey: companyWithdrawalKeys.all }),
      ]),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
