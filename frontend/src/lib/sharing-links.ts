import { queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type SharingLink = components["schemas"]["SharingLinkData"];

export const SHARING_KEY = ["finance", "sharing-links"] as const;

export function sharingLinksQueryOptions() {
  return queryOptions({
    queryKey: SHARING_KEY,
    queryFn: async ({ signal }) => {
      return dataOf(await api.GET("/sharing-links", { signal })).data;
    },
  });
}

export function useSharingLinks({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...sharingLinksQueryOptions(), enabled });
}
