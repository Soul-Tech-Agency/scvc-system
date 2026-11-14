import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { dataOf } from "@/lib/api/client";

import { payrollApi } from "./client";
import { payrollKeys } from "./keys";
import type { ProvisionBalanceData, StatementRowData } from "./provisions-types";

export type ProvisionBalance = ProvisionBalanceData;
export type StatementRow = StatementRowData;

export const provisionKeys = {
  all: [...payrollKeys.all, "provisions"] as const,
  list: (competence: string) => [...provisionKeys.all, "list", competence] as const,
  statement: (employeeId: string, from: string, to: string) =>
    [...provisionKeys.all, "statement", employeeId, from, to] as const,
};

export async function fetchProvisions(competence: string, signal?: AbortSignal): Promise<ProvisionBalance[]> {
  return dataOf(await payrollApi.GET("/payroll/provisions", { params: { query: { competence } }, signal })).data;
}

export async function fetchProvisionStatement(
  employeeId: string,
  range: { from: string; to: string },
  signal?: AbortSignal,
): Promise<StatementRow[]> {
  return dataOf(
    await payrollApi.GET("/payroll/provisions/{employee_id}", {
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
