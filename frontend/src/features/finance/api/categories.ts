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
  categoryKeys,
  categoryReportKeys,
  titleKeys,
  transactionKeys,
  type CategoryListParams,
  type CategoryReportParams,
} from "./keys";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";

export type Category = components["schemas"]["CategoryData"];
export type CategoryPage = components["schemas"]["CategoryListBody"];
export type CategoryReportLine = components["schemas"]["CategoryReportLineData"];
export type RegisterCategoryBody = components["schemas"]["RegisterCategoryBody"];

export const CATEGORY_PAGE_SIZE = 100;

export async function fetchCategories(
  params: CategoryListParams,
  signal?: AbortSignal,
): Promise<CategoryPage> {
  return dataOf(await api.GET("/categories", { params: { query: params }, signal }));
}

export async function fetchCategory(id: string, signal?: AbortSignal): Promise<Category> {
  return dataOf(await api.GET("/categories/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerCategory(body: RegisterCategoryBody): Promise<Category> {
  return dataOf(await api.POST("/categories", { body })).data;
}

export async function renameCategory(id: string, name: string): Promise<Category> {
  const result = await api.PATCH("/categories/{id}", { params: { path: { id } }, body: { name } });
  return dataOf(result).data;
}

export async function removeCategory(id: string): Promise<Category> {
  return dataOf(await api.DELETE("/categories/{id}", { params: { path: { id } } })).data;
}

export async function fetchCategoryReport(
  params: CategoryReportParams,
  signal?: AbortSignal,
): Promise<CategoryReportLine[]> {
  const result = await api.GET("/finance/reports/categories", { params: { query: params }, signal });
  return dataOf(result).data;
}

export function categoryListQueryOptions(params: CategoryListParams) {
  return queryOptions({
    queryKey: categoryKeys.list(params),
    queryFn: ({ signal }) => fetchCategories(params, signal),
  });
}

export function categoryQueryOptions(id: string) {
  return queryOptions({
    queryKey: categoryKeys.detail(id),
    queryFn: ({ signal }) => fetchCategory(id, signal),
  });
}

export function categoryReportQueryOptions(params: CategoryReportParams) {
  return queryOptions({
    queryKey: categoryReportKeys.report(params),
    queryFn: ({ signal }) => fetchCategoryReport(params, signal),
  });
}

export function useCategories(
  params: CategoryListParams,
  { enabled = true }: { enabled?: boolean } = {},
) {
  return useQuery({ ...categoryListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function useCategory(id: string | null, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...categoryQueryOptions(id ?? ""), enabled: enabled && id !== null });
}

export function useCategoryReport(
  params: CategoryReportParams,
  { enabled = true }: { enabled?: boolean } = {},
) {
  return useQuery({
    ...categoryReportQueryOptions(params),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useRegisterCategory() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerCategory,
    onSuccess: (category) => {
      queryClient.setQueryData(categoryKeys.detail(category.id), category);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: categoryKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: categoryReportKeys.all }),
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRenameCategory() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, name }: { id: string; name: string }) => renameCategory(id, name),
    onSuccess: (category) => {
      queryClient.setQueryData(categoryKeys.detail(category.id), category);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: categoryKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: categoryReportKeys.all }),
        queryClient.invalidateQueries({ queryKey: transactionKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: titleKeys.all }),
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useRemoveCategory() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeCategory,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: categoryKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: categoryReportKeys.all }),
      ]),
  });
}
