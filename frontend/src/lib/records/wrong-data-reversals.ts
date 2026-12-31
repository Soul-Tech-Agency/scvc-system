import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { SLOW_NOTICE_REFRESH_MS, isUnauthenticated } from "@/lib/query-client";

const ACTIONS = ["finance.settlement.remove_wrong_data", "finance.intercompany_payment.remove_wrong_data"];
const SHOWN_FOR_MS = 7 * 24 * 60 * 60 * 1_000;

export function useWrongDataReversalsQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: ["change-records", "wrong-data-reversals"],
    queryFn: async ({ signal }) => {
      const from = new Date(Date.now() - SHOWN_FOR_MS).toISOString();
      const lists = await Promise.all(
        ACTIONS.map(async (action) => {
          const query = { action, from, per_page: 100 };
          return dataOf(await api.GET("/change-records", { params: { query }, signal })).data;
        }),
      );
      return lists.flat().sort((left, right) => right.occurred_at.localeCompare(left.occurred_at));
    },
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : SLOW_NOTICE_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
