import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { ApiError } from "@/lib/api/api-error";
import { dataOf } from "@/lib/api/client";
import { EMPLOYEE_PAYMENTS_PER_PAGE, fetchEmployeePayments, type EmployeePayment } from "@/lib/records/employee-payments";

import { advancesTakenFrom, linesForNet, sumOf, type ReconciliationRow } from "../lib/reconciliation";
import { payrollApi } from "./client";
import { reconciliationKeys } from "./keys";

export const SALARY_CHANGED_CODE = "salary_changed";

export class UnsaidAdvancesError extends ApiError {
  readonly salary: EmployeePayment;

  constructor(salary: EmployeePayment) {
    super({
      status: 409,
      code: SALARY_CHANGED_CODE,
      message: "Nada foi salvo ainda. Confira quanto do vale volta para o funcionário e confirme de novo.",
    });
    this.salary = salary;
  }
}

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

async function fetchMonthSalaries(month: string, signal?: AbortSignal): Promise<EmployeePayment[]> {
  const salaries: EmployeePayment[] = [];
  for (let page = 1; ; page += 1) {
    const { data, meta } = await fetchEmployeePayments(
      { kind: "salary", status: "registered", from_month: month, to_month: month, page, per_page: EMPLOYEE_PAYMENTS_PER_PAGE },
      signal,
    );
    salaries.push(...data);
    if (data.length === 0 || page * EMPLOYEE_PAYMENTS_PER_PAGE >= meta.total) return salaries;
  }
}

export function useMonthSalaries(month: string, { enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: reconciliationKeys.salaries(month),
    queryFn: ({ signal }) => fetchMonthSalaries(month, signal),
    enabled,
  });
}

async function applyNet({ row, advances }: { row: ReconciliationRow; advances: number }): Promise<void> {
  const { net, payments } = row;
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
  if (sumOf(advancesTakenFrom(row, [salary])) !== advances) throw new UnsaidAdvancesError(salary);
  const body = { version: salary.version, lines: linesForNet(salary.salary_lines, salary.amount, net) };
  dataOf(await payrollApi.PUT("/employee-payments/{id}/salary-lines", { params, body }));
}

export function useApplyNet() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: applyNet,
    onSettled: () => {
      void queryClient.invalidateQueries();
    },
  });
}
