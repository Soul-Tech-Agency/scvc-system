import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type AssistantConnection = components["schemas"]["ConnectionData"];
export type AssistantConnectionPage = components["schemas"]["ConnectionListBody"];
export type AssistantConnectionView = "own" | "company";

export const ASSISTANT_CONNECTIONS_PAGE_SIZE = 100;
export const ASSISTANT_CONNECTIONS_PATH = "/assistentes";

export const assistantConnectionKeys = {
  all: ["assistant-connections"] as const,
  list: (view: AssistantConnectionView) => ["assistant-connections", "list", view] as const,
};

export async function listAssistantConnections(
  view: AssistantConnectionView,
  signal?: AbortSignal,
): Promise<AssistantConnectionPage> {
  const result = await api.GET("/assistant-connections", {
    params: { query: { view, per_page: ASSISTANT_CONNECTIONS_PAGE_SIZE } },
    signal,
  });
  return dataOf(result);
}

export function assistantConnectionsQueryOptions(view: AssistantConnectionView) {
  return queryOptions({
    queryKey: assistantConnectionKeys.list(view),
    queryFn: ({ signal }) => listAssistantConnections(view, signal),
  });
}

export function isConnectedToCompany(
  connections: readonly AssistantConnection[],
  companyId: string,
): boolean {
  return connections.some(
    (connection) =>
      !connection.revoked_at &&
      (connection.companies ?? []).some((row) => row.company_id === companyId && !row.removed_at),
  );
}
