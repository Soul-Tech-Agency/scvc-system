import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useCallback } from "react";

import { isApiError } from "@/lib/api/api-error";

import { companyKeys } from "./keys";

export function isForbidden(error: unknown): boolean {
  return isApiError(error) && error.status === 403;
}

export function refreshPermissionsOnForbidden(queryClient: QueryClient, error: unknown): void {
  if (isForbidden(error)) {
    void queryClient.invalidateQueries({ queryKey: companyKeys.all });
  }
}

export function useRefreshPermissionsOnForbidden(): (error: unknown) => void {
  const queryClient = useQueryClient();
  return useCallback((error: unknown) => refreshPermissionsOnForbidden(queryClient, error), [queryClient]);
}
