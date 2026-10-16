import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

import { companyHeader, scopeKey, type RecordScope, type RequestScope } from "./scope";

export type Product = components["schemas"]["ProductData"];
export type ProductPage = components["schemas"]["ProductListBody"];
export type ProductListParams = NonNullable<
  operations["inventory_product_list"]["parameters"]["query"]
>;

export const productKeys = {
  all: ["products"] as const,
  lists: () => [...productKeys.all, "list"] as const,
  list: (params: ProductListParams, scope?: RecordScope) =>
    [...productKeys.lists(), { ...params, ...scopeKey(scope) }] as const,
  details: () => [...productKeys.all, "detail"] as const,
  detail: (id: string, scope?: RecordScope) =>
    [...productKeys.details(), id, scopeKey(scope)] as const,
};

export async function fetchProducts(
  params: ProductListParams,
  { signal, ...scope }: RequestScope = {},
): Promise<ProductPage> {
  const result = await api.GET("/products", {
    params: { query: params, header: companyHeader(scope) },
    signal,
  });
  return dataOf(result);
}

export async function fetchProduct(
  id: string,
  { signal, ...scope }: RequestScope = {},
): Promise<Product> {
  const result = await api.GET("/products/{id}", {
    params: { path: { id }, header: companyHeader(scope) },
    signal,
  });
  return dataOf(result).data;
}

export function productListQueryOptions(params: ProductListParams, scope?: RecordScope) {
  return queryOptions({
    queryKey: productKeys.list(params, scope),
    queryFn: ({ signal }) => fetchProducts(params, { ...scope, signal }),
  });
}

export function productQueryOptions(id: string, scope?: RecordScope) {
  return queryOptions({
    queryKey: productKeys.detail(id, scope),
    queryFn: ({ signal }) => fetchProduct(id, { ...scope, signal }),
  });
}
