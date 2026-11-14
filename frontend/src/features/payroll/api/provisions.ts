import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { API_BASE_URL, createApiClient, dataOf } from "@/lib/api/client";

import { payrollKeys } from "./keys";
import type {
  PendingBalanceFields,
  PendingStatementFields,
  ProvisionBalanceData,
  ProvisionPaths,
  StatementRowData,
} from "./provisions-types";

const provisionsApi = createApiClient<ProvisionPaths>(API_BASE_URL);

export type ProvisionBalance = ProvisionBalanceData & PendingBalanceFields;
export type StatementRow = StatementRowData & PendingStatementFields;

export const provisionKeys = {
  all: [...payrollKeys.all, "provisions"] as const,
  list: (competence: string) => [...provisionKeys.all, "list", competence] as const,
  statement: (employeeId: string, from: string, to: string) =>
    [...provisionKeys.all, "statement", employeeId, from, to] as const,
};

export async function fetchProvisions(competence: string, signal?: AbortSignal): Promise<ProvisionBalance[]> {
  return dataOf(await provisionsApi.GET("/payroll/provisions", { params: { query: { competence } }, signal })).data;
}

export async function fetchProvisionStatement(
  employeeId: string,
  range: { from: string; to: string },
  signal?: AbortSignal,
): Promise<StatementRow[]> {
  return dataOf(
    await provisionsApi.GET("/payroll/provisions/{employee_id}", {
      params: { path: { employee_id: employeeId }, query: range },
      signal,
    }),
  ).data;
}

export function useProvisions(competence: string | null) {
  return useQuery({
    queryKey: provisionKeys.list(competence ?? ""),
    queryFn: ({ signal }) => fetchProvisions(competence ?? "", signal),
    enabled: competence !== null,
    placeholderData: keepPreviousData,
    refetchOnMount: "always",
  });
}

export function useProvisionStatement(employeeId: string | null, range: { from: string; to: string }) {
  return useQuery({
    queryKey: provisionKeys.statement(employeeId ?? "", range.from, range.to),
    queryFn: ({ signal }) => fetchProvisionStatement(employeeId ?? "", range, signal),
    enabled: employeeId !== null,
    refetchOnMount: "always",
    placeholderData: (previous, previousQuery) =>
      previousQuery?.queryKey[3] === employeeId ? previous : undefined,
  });
}
