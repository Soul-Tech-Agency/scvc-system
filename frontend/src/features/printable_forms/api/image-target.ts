import { useQuery } from "@tanstack/react-query";

import { companyHeaders } from "@/lib/api/client";

import { body, formsApi } from "./client";
import { formsKeys } from "./keys";
import type { Template } from "./types";

async function fetchImageTarget(companyId: string, id: string, signal?: AbortSignal): Promise<Template> {
  return body(
    await formsApi.GET("/printable-forms/templates/{id}", {
      params: { path: { id } },
      headers: companyHeaders(companyId),
      signal,
    }),
  );
}

export function useImageTarget(companyId: string, id: string, { enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: formsKeys.imageTarget(companyId, id),
    queryFn: ({ signal }) => fetchImageTarget(companyId, id, signal),
    enabled,
    staleTime: 0,
    refetchOnWindowFocus: false,
    retry: false,
  });
}
