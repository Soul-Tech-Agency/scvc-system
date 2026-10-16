import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import {
  productKeys,
  productListQueryOptions,
  productQueryOptions,
  type Product,
  type ProductListParams,
} from "@/lib/records/products";
import { stockBalanceKeys } from "@/lib/records/stock-balances";

export type RegisterProductBody = components["schemas"]["RegisterProductBody"];
export type UpdateProductBody = components["schemas"]["UpdateProductBody"];

export async function registerProduct(body: RegisterProductBody): Promise<Product> {
  return dataOf(await api.POST("/products", { body })).data;
}

export async function updateProduct(id: string, body: UpdateProductBody): Promise<Product> {
  return dataOf(await api.PATCH("/products/{id}", { params: { path: { id } }, body })).data;
}

export async function removeProduct(id: string): Promise<Product> {
  return dataOf(await api.DELETE("/products/{id}", { params: { path: { id } } })).data;
}

export function useProducts(params: ProductListParams, { enabled = true } = {}) {
  return useQuery({
    ...productListQueryOptions(params),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useProduct(id: string | null, { enabled = true } = {}) {
  return useQuery({ ...productQueryOptions(id ?? ""), enabled: enabled && id !== null });
}

export function useRegisterProduct() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerProduct,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: productKeys.lists() }),
  });
}

export function useUpdateProduct(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateProductBody) => updateProduct(id, body),
    onSuccess: (product) => {
      queryClient.setQueryData(productKeys.detail(id), product);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: productKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
      ]);
    },
  });
}

export function useRemoveProduct() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: removeProduct,
    onSettled: () => queryClient.invalidateQueries({ queryKey: productKeys.lists() }),
  });
}
