import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { isNotFound } from "../lib/page-errors";
import { qualityStandardKeys, type QualityStandardListParams } from "./keys";

export type QualityStandard = components["schemas"]["QualityStandardData"];
export type QualityStandardPage = components["schemas"]["QualityStandardListBody"];
export type QualityItemData = components["schemas"]["QualityItemData"];
export type QualityItemBody = components["schemas"]["QualityItemBody"];

export const QUALITY_STANDARDS_PARAMS: QualityStandardListParams = { per_page: 100 };

export async function fetchQualityStandards(
  params: QualityStandardListParams,
  signal?: AbortSignal,
): Promise<QualityStandardPage> {
  return dataOf(await api.GET("/quality-standards", { params: { query: params }, signal }));
}

export async function fetchQualityStandard(productId: string, signal?: AbortSignal): Promise<QualityStandard> {
  return dataOf(
    await api.GET("/quality-standards/{product_id}", { params: { path: { product_id: productId } }, signal }),
  ).data;
}

export async function fetchProductStandard(productId: string, signal?: AbortSignal): Promise<QualityStandard | null> {
  try {
    return await fetchQualityStandard(productId, signal);
  } catch (error) {
    if (isNotFound(error)) return null;
    throw error;
  }
}

export async function updateQualityStandard(productId: string, items: QualityItemBody[]): Promise<QualityStandard> {
  return dataOf(
    await api.PATCH("/quality-standards/{product_id}", {
      params: { path: { product_id: productId } },
      body: { items },
    }),
  ).data;
}

export function qualityStandardListQueryOptions(params: QualityStandardListParams = QUALITY_STANDARDS_PARAMS) {
  return queryOptions({
    queryKey: qualityStandardKeys.list(params),
    queryFn: ({ signal }) => fetchQualityStandards(params, signal),
  });
}

export function qualityStandardQueryOptions(productId: string) {
  return queryOptions({
    queryKey: qualityStandardKeys.detail(productId),
    queryFn: ({ signal }) => fetchQualityStandard(productId, signal),
  });
}

export function productStandardQueryOptions(productId: string) {
  return queryOptions({
    queryKey: [...qualityStandardKeys.detail(productId), "or-none"] as const,
    queryFn: ({ signal }) => fetchProductStandard(productId, signal),
  });
}

export function useQualityStandards({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...qualityStandardListQueryOptions(), enabled });
}

export function useQualityStandard(productId: string) {
  return useQuery({ ...qualityStandardQueryOptions(productId), retry: false });
}

export function useProductStandard(productId: string | null, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    ...productStandardQueryOptions(productId ?? ""),
    enabled: enabled && productId !== null,
  });
}

export function useUpdateQualityStandard() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ productId, items }: { productId: string; items: QualityItemBody[] }) =>
      updateQualityStandard(productId, items),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => queryClient.invalidateQueries({ queryKey: qualityStandardKeys.all }),
  });
}
