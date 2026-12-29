import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

export const POSSIBLE_DUPLICATES_KEY = ["weighing", "tickets", "count", "conferir_duplicado"] as const;

export function possibleDuplicateCountQueryOptions() {
  return queryOptions({
    queryKey: POSSIBLE_DUPLICATES_KEY,
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/tickets", { params: { query: { possible_duplicate: true, per_page: 1 } }, signal })).meta
        .total,
  });
}
