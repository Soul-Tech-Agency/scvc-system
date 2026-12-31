import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { hasPermission, type Membership } from "@/lib/permissions";
import { isUnauthenticated } from "@/lib/query-client";

export const PENDING_EXPENSES_REFRESH_MS = 60_000;

const PENDING_EXPENSES = { pending_expense: true, per_page: 100 };

export const PENDING_EXPENSES_KEY = ["procurement", "purchase-requests", "list", PENDING_EXPENSES] as const;

export function canRecordRequestExpense(membership: Membership): boolean {
  return (
    hasPermission(membership, "purchase_request:read") &&
    (hasPermission(membership, "title:create") || hasPermission(membership, "input_purchase:create"))
  );
}

export function usePendingExpensesQuery(enabled: boolean, inHiddenTab: boolean) {
  return useQuery({
    queryKey: PENDING_EXPENSES_KEY,
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/purchase-requests", { params: { query: PENDING_EXPENSES }, signal })),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : PENDING_EXPENSES_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}
