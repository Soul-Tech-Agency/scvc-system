import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import {
  categoryKeys,
  inCompany,
  titleKeys,
  transactionKeys,
  type CategoryListParams,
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
  companyId?: string,
): Promise<CategoryPage> {
  return dataOf(
    await api.GET("/categories", { params: { query: params }, signal, headers: companyHeaders(companyId) }),
  );
}

export async function fetchCategory(id: string, signal?: AbortSignal, companyId?: string): Promise<Category> {
  return dataOf(
    await api.GET("/categories/{id}", { params: { path: { id } }, signal, headers: companyHeaders(companyId) }),
  ).data;
}

export async function registerCategory(body: RegisterCategoryBody, companyId?: string): Promise<Category> {
  return dataOf(await api.POST("/categories", { body, headers: companyHeaders(companyId) })).data;
}

export async function renameCategory(id: string, name: string): Promise<Category> {
  const result = await api.PATCH("/categories/{id}", { params: { path: { id } }, body: { name } });
  return dataOf(result).data;
}

export async function removeCategory(id: string): Promise<Category> {
  return dataOf(await api.DELETE("/categories/{id}", { params: { path: { id } } })).data;
}

export function categoryListQueryOptions(params: CategoryListParams, companyId?: string) {
  return queryOptions({
    queryKey: inCompany(categoryKeys.list(params), companyId),
    queryFn: ({ signal }) => fetchCategories(params, signal, companyId),
  });
}

export function categoryQueryOptions(id: string, companyId?: string) {
  return queryOptions({
    queryKey: inCompany(categoryKeys.detail(id), companyId),
    queryFn: ({ signal }) => fetchCategory(id, signal, companyId),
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

export function useRegisterCategory(companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: RegisterCategoryBody) => registerCategory(body, companyId),
    onSuccess: (category) => {
      queryClient.setQueryData(inCompany(categoryKeys.detail(category.id), companyId), category);
      return queryClient.invalidateQueries({ queryKey: categoryKeys.lists() });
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
    onSettled: () => queryClient.invalidateQueries({ queryKey: categoryKeys.lists() }),
  });
}
