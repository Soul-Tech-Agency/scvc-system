import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useCallback } from "react";

import {
  clearActiveCompanyId,
  getActiveCompanyId,
  setActiveCompanyId,
} from "@/lib/active-company";

import { accountKeys, isAccountQuery } from "./keys";
import type { Company } from "./queries";

export type Entry =
  | { kind: "company"; companyId: string }
  | { kind: "picker" };

export function entryAfterLogin(
  companies: readonly Company[],
  storedId: string | null,
): Entry {
  if (storedId && companies.some((company) => company.id === storedId)) {
    return { kind: "company", companyId: storedId };
  }
  if (companies.length === 1) {
    return { kind: "company", companyId: companies[0].id };
  }
  return { kind: "picker" };
}

export function forgetCompanyData(queryClient: QueryClient): void {
  queryClient.removeQueries({ predicate: (query) => !isAccountQuery(query.queryKey) });
}

export function switchActiveCompany(queryClient: QueryClient, companyId: string): void {
  setActiveCompanyId(companyId);
  forgetCompanyData(queryClient);
}

export function useSwitchActiveCompany(): (companyId: string) => void {
  const queryClient = useQueryClient();
  return useCallback(
    (companyId: string) => switchActiveCompany(queryClient, companyId),
    [queryClient],
  );
}

export function useLeaveActiveCompany(): (companyId: string) => void {
  const queryClient = useQueryClient();
  return useCallback(
    (companyId: string) => {
      queryClient.setQueryData<Company[]>(accountKeys.companies(), (companies) =>
        companies?.filter((company) => company.id !== companyId),
      );
      if (getActiveCompanyId() === companyId) clearActiveCompanyId();
      forgetCompanyData(queryClient);
      void queryClient.invalidateQueries({ queryKey: accountKeys.companies() });
    },
    [queryClient],
  );
}
