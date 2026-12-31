import { MutationCache, QueryCache, QueryClient } from "@tanstack/react-query";

import { ApiError, isCompanyRequired } from "@/lib/api/api-error";

export const DEFAULT_STALE_TIME = 30_000;
export const SLOW_NOTICE_REFRESH_MS = 300_000;
const MAX_RETRIES = 2;

type CreateQueryClientOptions = {
  onUnauthenticated: () => void;
  onCompanyRequired?: () => void;
};

export function isUnauthenticated(error: unknown): boolean {
  return error instanceof ApiError && error.status === 401;
}

export function shouldRetry(failureCount: number, error: unknown): boolean {
  const isTransient =
    error instanceof ApiError && (error.status === 0 || error.status >= 500);
  return isTransient && failureCount < MAX_RETRIES;
}

export function createQueryClient({
  onUnauthenticated,
  onCompanyRequired,
}: CreateQueryClientOptions): QueryClient {
  const handleError = (error: unknown) => {
    if (isUnauthenticated(error)) onUnauthenticated();
    else if (isCompanyRequired(error)) onCompanyRequired?.();
  };

  return new QueryClient({
    queryCache: new QueryCache({ onError: handleError }),
    mutationCache: new MutationCache({ onError: handleError }),
    defaultOptions: {
      queries: {
        staleTime: DEFAULT_STALE_TIME,
        retry: shouldRetry,
      },
      mutations: {
        networkMode: "always",
      },
    },
  });
}
