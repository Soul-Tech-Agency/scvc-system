import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { ApiError } from "@/lib/api/api-error";
import { dataOf } from "@/lib/api/client";

import { linesForNet, type ReconciliationRow } from "../lib/reconciliation";
import { payrollApi } from "./client";
import { reconciliationKeys } from "./keys";

export const SALARY_CHANGED_CODE = "salary_changed";

async function fetchReconciliation(competence: string, signal?: AbortSignal): Promise<ReconciliationRow[]> {
  return dataOf(
    await payrollApi.GET("/payroll/reconciliation", { params: { query: { competence, run_type: "monthly" } }, signal }),
  ).data;
}

export function useReconciliation(competence: string) {
  return useQuery({
    queryKey: reconciliationKeys.month(competence),
    queryFn: ({ signal }) => fetchReconciliation(competence, signal),
  });
}

async function applyNet({ net, payments }: ReconciliationRow): Promise<void> {
  const [shown] = payments;
  const params = { path: { id: shown.id } };
  const salary = dataOf(await payrollApi.GET("/employee-payments/{id}", { params })).data;
  if (salary.amount !== shown.amount) {
    throw new ApiError({
      status: 409,
      code: SALARY_CHANGED_CODE,
      message: "O salário mudou enquanto você conferia. Confira os valores de novo.",
    });
  }
  const body = { version: salary.version, lines: linesForNet(salary.salary_lines, salary.amount, net) };
  dataOf(await payrollApi.PUT("/employee-payments/{id}/salary-lines", { params, body }));
}

export function useApplyNet() {
  const queryClient = useQueryClient();
  return useMutation({ mutationFn: applyNet, onSettled: () => queryClient.invalidateQueries() });
}
