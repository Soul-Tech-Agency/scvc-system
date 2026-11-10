import { useQuery } from "@tanstack/react-query";

import { API_BASE_URL, createApiClient, dataOf } from "@/lib/api/client";

import { TARGET_PARAM, type AttachLink } from "../lib/link";
import type { paths } from "@/lib/api/schema";

import type { AttachTargets } from "./paths";

const attachApi = createApiClient<paths>(API_BASE_URL);

export const attachKeys = {
  all: ["finance", "attach-targets"] as const,
  of: (link: AttachLink) => [...attachKeys.all, link.companyId, link.kind, link.ids.join(",")] as const,
};

// The company is always the link's, sent explicitly: the member's active company is never touched (AC-5).
export async function fetchAttachTargets(link: AttachLink, signal?: AbortSignal): Promise<AttachTargets> {
  return dataOf(
    await attachApi.GET("/attach-targets", {
      params: { query: { target: TARGET_PARAM[link.kind], ids: link.ids.join(",") } },
      headers: { "X-Company-Id": link.companyId },
      signal,
    }),
  ).data;
}

export function useAttachTargets(link: AttachLink | null, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: link ? attachKeys.of(link) : attachKeys.all,
    queryFn: ({ signal }) => (link ? fetchAttachTargets(link, signal) : Promise.reject(new Error("no link"))),
    enabled: enabled && link !== null,
    staleTime: 0,
    retry: false,
  });
}
