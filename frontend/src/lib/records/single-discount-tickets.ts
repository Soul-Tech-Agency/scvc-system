import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

import { scaleRefreshing } from "./scale-review-summary";

export const SINGLE_DISCOUNTS_KEY = ["weighing", "tickets", "count", "desconto_unico"] as const;

export function useSingleDiscountTicketsQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: SINGLE_DISCOUNTS_KEY,
    queryFn: async ({ signal }) => {
      const { data, meta } = dataOf(
        await api.GET("/tickets", { params: { query: { single_discount_waiting: true, per_page: 1 } }, signal }),
      );
      return { total: meta.total, newestAt: data.length > 0 ? Date.parse(data[0].second_weighing_at) : 0 };
    },
    ...scaleRefreshing(enabled, inHiddenTab),
  });
}
