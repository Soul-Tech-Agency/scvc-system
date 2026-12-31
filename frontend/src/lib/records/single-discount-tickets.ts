import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

export const SINGLE_DISCOUNTS_KEY = ["weighing", "tickets", "count", "desconto_unico"] as const;

export function singleDiscountCountQueryOptions() {
  return queryOptions({
    queryKey: SINGLE_DISCOUNTS_KEY,
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/tickets", { params: { query: { single_discount_waiting: true, per_page: 1 } }, signal }))
        .meta.total,
  });
}
