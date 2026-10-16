import { useQuery } from "@tanstack/react-query";

import { useCan } from "@/lib/account/active-company-context";
import { api, dataOf } from "@/lib/api/client";
import { integrationKeyScopeKeys } from "@/lib/integration-key-keys";

import { auditActorKeys } from "./keys";
import type { IntegrationKey, Member } from "./types";

export const ACTORS_PAGE_SIZE = 100;

type Page<T> = { data: T[]; meta: { total: number } };

export async function fetchAllPages<T>(fetchPage: (page: number) => Promise<Page<T>>): Promise<T[]> {
  const rows: T[] = [];
  for (let page = 1; ; page += 1) {
    const result = await fetchPage(page);
    rows.push(...result.data);
    if (result.data.length === 0 || rows.length >= result.meta.total) return rows;
  }
}

export async function fetchMembers(signal?: AbortSignal): Promise<Member[]> {
  return fetchAllPages(async (page) =>
    dataOf(
      await api.GET("/members", {
        params: { query: { page, per_page: ACTORS_PAGE_SIZE } },
        signal,
      }),
    ),
  );
}

export async function fetchIntegrationKeys(signal?: AbortSignal): Promise<IntegrationKey[]> {
  return fetchAllPages(async (page) =>
    dataOf(
      await api.GET("/integration-keys", {
        params: { query: { page, per_page: ACTORS_PAGE_SIZE } },
        signal,
      }),
    ),
  );
}

export function useActorLists({ enabled }: { enabled: boolean }) {
  const canReadMembers = useCan("member:read");
  const canReadKeys = useCan("integration_key:read");
  const members = useQuery({
    queryKey: auditActorKeys.members(),
    queryFn: ({ signal }) => fetchMembers(signal),
    enabled: enabled && canReadMembers,
  });
  const keys = useQuery({
    queryKey: integrationKeyScopeKeys.names(),
    queryFn: ({ signal }) => fetchIntegrationKeys(signal),
    enabled: enabled && canReadKeys,
  });
  return {
    members: members.data ?? [],
    keys: keys.data ?? [],
    isLoading: (canReadMembers && enabled && members.isPending) || (canReadKeys && enabled && keys.isPending),
    isError: members.isError || keys.isError,
    refetch: () => {
      if (members.isError) void members.refetch();
      if (keys.isError) void keys.refetch();
    },
  };
}
