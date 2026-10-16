import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { fetchProducts, type Product } from "@/lib/records/products";

export type ProductTax = components["schemas"]["ProductTaxData"];
export type UpdateProductTaxBody = components["schemas"]["UpdateProductTaxBody"];

export const PRODUCT_TAX_PAGE_SIZE = 100;
export const PRODUCT_READ_LIMIT = 1_000;

export type ProductCatalog = { products: Product[]; truncated: boolean };

export const productTaxKeys = {
  all: ["product-taxes"] as const,
  list: () => [...productTaxKeys.all, "list"] as const,
  catalog: () => [...productTaxKeys.all, "products"] as const,
  search: (search: string) => [...productTaxKeys.all, "products", { search }] as const,
};

type Page<T> = { data: T[]; meta: { total: number } };

async function readAll<T>(
  readPage: (page: number) => Promise<Page<T>>,
  limit = Number.POSITIVE_INFINITY,
): Promise<{ rows: T[]; total: number }> {
  const rows: T[] = [];
  let total = 0;
  for (let page = 1; ; page += 1) {
    const result = await readPage(page);
    rows.push(...result.data);
    total = result.meta.total;
    const lastPage = result.data.length < PRODUCT_TAX_PAGE_SIZE;
    if (lastPage || rows.length >= total || rows.length >= limit) break;
  }
  return { rows: rows.slice(0, limit), total };
}

export async function fetchAllProductTaxes(signal?: AbortSignal): Promise<ProductTax[]> {
  const { rows } = await readAll(async (page) =>
    dataOf(
      await api.GET("/product-taxes", {
        params: { query: { page, per_page: PRODUCT_TAX_PAGE_SIZE } },
        signal,
      }),
    ),
  );
  return rows;
}

export async function fetchProductCatalog(signal?: AbortSignal): Promise<ProductCatalog> {
  const { rows, total } = await readAll(
    (page) => fetchProducts({ page, per_page: PRODUCT_TAX_PAGE_SIZE }, { signal }),
    PRODUCT_READ_LIMIT,
  );
  return { products: rows, truncated: total > PRODUCT_READ_LIMIT };
}

export async function searchProductCatalog(search: string, signal?: AbortSignal): Promise<Product[]> {
  const page = await fetchProducts({ page: 1, per_page: PRODUCT_TAX_PAGE_SIZE, search }, { signal });
  return page.data;
}

export async function updateProductTax(productId: string, body: UpdateProductTaxBody): Promise<ProductTax> {
  return dataOf(
    await api.PATCH("/product-taxes/{product_id}", {
      params: { path: { product_id: productId } },
      body,
    }),
  ).data;
}

export function useProductTaxes() {
  return useQuery({
    queryKey: productTaxKeys.list(),
    queryFn: ({ signal }) => fetchAllProductTaxes(signal),
  });
}

export function useProductCatalog({ enabled = true } = {}) {
  return useQuery({
    queryKey: productTaxKeys.catalog(),
    queryFn: ({ signal }) => fetchProductCatalog(signal),
    enabled,
  });
}

export function useProductSearch(search: string, { enabled = true } = {}) {
  return useQuery({
    queryKey: productTaxKeys.search(search),
    queryFn: ({ signal }) => searchProductCatalog(search, signal),
    enabled,
  });
}

export function useUpdateProductTax() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ productId, body }: { productId: string; body: UpdateProductTaxBody }) =>
      updateProductTax(productId, body),
    onSuccess: (saved) => {
      queryClient.setQueryData<ProductTax[]>(productTaxKeys.list(), (rows) =>
        rows
          ? rows.some((row) => row.product_id === saved.product_id)
            ? rows.map((row) => (row.product_id === saved.product_id ? saved : row))
            : [...rows, saved]
          : rows,
      );
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: productTaxKeys.list() }),
  });
}
