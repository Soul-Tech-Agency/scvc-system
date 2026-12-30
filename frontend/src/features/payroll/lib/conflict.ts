import type { QueryClient, QueryKey } from "@tanstack/react-query";

import { isApiError } from "@/lib/api/api-error";

export const REFRESH_LABEL = "Atualizar";
export const RELOAD_RUN_LABEL = "Recarregar a folha";
export const RELOAD_LABEL = "Recarregar";
export const CONFLICT_CODES: readonly string[] = ["conflict", "run_changed"];

export function isConflict(error: unknown): boolean {
  return isApiError(error) && error.status === 409 && CONFLICT_CODES.includes(error.code);
}

export function invalidateOnConflict(queryClient: QueryClient, error: unknown, queryKey: QueryKey): void {
  if (isConflict(error)) void queryClient.invalidateQueries({ queryKey });
}
