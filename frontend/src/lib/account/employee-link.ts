import { queryOptions, useQuery } from "@tanstack/react-query";

import { dataOf } from "@/lib/api/client";
import { pendingApi, type OwnEmployeeData } from "@/lib/api/pending";

import { SHELL_ENTRY_STALE_TIME } from "./queries";

export type OwnEmployee = OwnEmployeeData;

export const ownEmployeeKeys = {
  all: ["employees", "me"] as const,
  detail: (companyId: string | null) => [...ownEmployeeKeys.all, companyId ?? ""] as const,
};

export async function fetchOwnEmployee(signal?: AbortSignal): Promise<OwnEmployee> {
  return dataOf(await pendingApi.GET("/employees/me", { signal })).data;
}

export function ownEmployeeOptions(companyId: string | null) {
  return queryOptions({
    queryKey: ownEmployeeKeys.detail(companyId),
    queryFn: ({ signal }) => fetchOwnEmployee(signal),
    staleTime: SHELL_ENTRY_STALE_TIME,
    retry: false,
  });
}

export type EmployeeLink = {
  isEmployee: boolean;
  isSettled: boolean;
};

export function useEmployeeLink(companyId: string | null, enabled: boolean): EmployeeLink {
  const query = useQuery({ ...ownEmployeeOptions(companyId), enabled });
  return {
    isEmployee: enabled && query.isSuccess,
    isSettled: !enabled || query.isSuccess || query.isError,
  };
}
