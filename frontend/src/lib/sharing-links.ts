import { queryOptions, useQuery } from "@tanstack/react-query";
import createClient from "openapi-fetch";

import { API_BASE_URL, apiMiddleware, dataOf } from "@/lib/api/client";
import type { components, paths } from "@/lib/api/shared-accounts-contract";

// Temporary: the sharing-links routes are not in lib/api/schema.ts yet. Delete this client and
// the contract file lib/api/shared-accounts-contract.ts when schema.ts is regenerated (ADR 0025).
export const sharedApi = createClient<paths>({ baseUrl: API_BASE_URL, credentials: "include" });
sharedApi.use(apiMiddleware);

export type SharedPaths = paths;
export type SharingLink = components["schemas"]["SharingLink"];

// Same value as [FINANCE_SCOPE, "sharing-links"]: lib cannot import the finance feature.
export const SHARING_KEY = ["finance", "sharing-links"] as const;

export function sharingLinksQueryOptions() {
  return queryOptions({
    queryKey: SHARING_KEY,
    queryFn: async ({ signal }) => {
      const body = dataOf(await sharedApi.GET("/sharing-links", { signal }));
      return body.data ?? [];
    },
  });
}

export function useSharingLinks({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...sharingLinksQueryOptions(), enabled });
}
