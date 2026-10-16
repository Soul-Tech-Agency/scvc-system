import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { instantMoment } from "../lib/moment";
import { boardPriceKeys, categoryReportKeys, saleKeys, titleKeys, type BoardPriceListParams } from "./keys";

export type BoardPrice = components["schemas"]["BoardPriceData"];
export type BoardPricePage = components["schemas"]["BoardPriceListBody"];
export type RegisterBoardPriceBody = components["schemas"]["RegisterBoardPriceBody"];

export const IN_EFFECT_PAGE_SIZE = 100;

export async function fetchBoardPrices(
  params: BoardPriceListParams,
  signal?: AbortSignal,
): Promise<BoardPricePage> {
  return dataOf(await api.GET("/board-prices", { params: { query: params }, signal }));
}

export async function fetchBoardPrice(id: string, signal?: AbortSignal): Promise<BoardPrice> {
  return dataOf(await api.GET("/board-prices/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerBoardPrice(body: RegisterBoardPriceBody): Promise<BoardPrice> {
  return dataOf(await api.POST("/board-prices", { body })).data;
}

export async function removeBoardPrice(id: string): Promise<BoardPrice> {
  return dataOf(await api.DELETE("/board-prices/{id}", { params: { path: { id } } })).data;
}

export function boardPriceListQueryOptions(params: BoardPriceListParams) {
  return queryOptions({
    queryKey: boardPriceKeys.list(params),
    queryFn: ({ signal }) => fetchBoardPrices(params, signal),
  });
}

export function inEffectParams(at: string): BoardPriceListParams {
  return { in_effect_at: at, per_page: IN_EFFECT_PAGE_SIZE };
}

export function dayParams(productId: string, date: string): BoardPriceListParams {
  return { product_id: productId, in_effect_on: date, per_page: IN_EFFECT_PAGE_SIZE };
}

export function useBoardPrices(params: BoardPriceListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...boardPriceListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function useBoardPricesInEffect(at: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...boardPriceListQueryOptions(inEffectParams(at)), enabled });
}

export function inEffectNowQueryOptions() {
  return queryOptions({
    queryKey: [...boardPriceKeys.lists(), "in-effect-now"] as const,
    queryFn: ({ signal }) => fetchBoardPrices(inEffectParams(instantMoment(Date.now())), signal),
  });
}

export function useBoardPricesInEffectNow({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...inEffectNowQueryOptions(), enabled });
}

export function useBoardPricesOfDay(productId: string | null, date: string | null) {
  return useQuery({
    ...boardPriceListQueryOptions(dayParams(productId ?? "", date ?? "")),
    enabled: productId !== null && date !== null,
  });
}

function refreshPrices(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: boardPriceKeys.all }),
    queryClient.invalidateQueries({ queryKey: saleKeys.all }),
    queryClient.invalidateQueries({ queryKey: titleKeys.all }),
    queryClient.invalidateQueries({ queryKey: categoryReportKeys.all }),
  ]);
}

export function useRegisterBoardPrice() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerBoardPrice,
    onSuccess: () => refreshPrices(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveBoardPrice() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeBoardPrice,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: boardPriceKeys.all }),
  });
}
