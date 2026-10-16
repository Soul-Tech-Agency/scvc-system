import { queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { hasPermission } from "@/lib/permissions";

import { responsibleKeys } from "./keys";

export type CompanyMember = components["schemas"]["MemberDetailsData"];

export const MEMBERS_PAGE_SIZE = 100;
export const TICKET_READ = "ticket:read";

export function canSeeTickets(member: Pick<CompanyMember, "role" | "permissions">): boolean {
  return hasPermission(member, TICKET_READ);
}

export async function fetchEligibleResponsibles(signal?: AbortSignal): Promise<CompanyMember[]> {
  const result = await api.GET("/members", {
    params: { query: { per_page: MEMBERS_PAGE_SIZE } },
    signal,
  });
  return dataOf(result).data.filter(canSeeTickets);
}

export function responsiblesQueryOptions() {
  return queryOptions({
    queryKey: responsibleKeys.all,
    queryFn: ({ signal }) => fetchEligibleResponsibles(signal),
  });
}

export function useEligibleResponsibles({ enabled = true } = {}) {
  return useQuery({ ...responsiblesQueryOptions(), enabled });
}
