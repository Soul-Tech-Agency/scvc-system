import { HttpResponse } from "msw";
import { createOpenApiHttp } from "openapi-msw";

import type { ProvisionBalance, StatementRow } from "@/features/payroll/api/provisions";
import type { AmountsData, ProvisionPaths } from "@/features/payroll/api/provisions-types";

import { API_URL } from "../msw/http";
import { server } from "../msw/server";
import type { Failure } from "./handlers";

const provisionsHttp = createOpenApiHttp<ProvisionPaths>({ baseUrl: API_URL });

export function amounts(
  vacation: number,
  vacationCharges: number,
  thirteenth: number,
  thirteenthCharges: number,
): AmountsData {
  return {
    vacation,
    vacation_charges: vacationCharges,
    thirteenth,
    thirteenth_charges: thirteenthCharges,
    total: vacation + vacationCharges + thirteenth + thirteenthCharges,
  };
}

export function aProvisionBalance(overrides: Partial<ProvisionBalance> = {}): ProvisionBalance {
  return {
    employee_id: "01960000-0000-7000-8000-0000000e0001",
    employee_name: "Ana Souza",
    employee_purged: false,
    terminated_on: null,
    month: amounts(25_833, 7_177, 21_667, 2_333),
    balance: amounts(165_000, 47_010, 90_000, 8_000),
    ...overrides,
  };
}

export function aStatementRow(overrides: Partial<StatementRow> = {}): StatementRow {
  return {
    competence: "2026-10-01",
    kind: "accrual",
    amounts: amounts(25_833, 7_177, 21_667, 2_333),
    base_salary: 260_000,
    variable_average: 0,
    months_counted: 1,
    balance: amounts(165_000, 47_010, 90_000, 8_000),
    run_type: null,
    version: null,
    recorded_at: null,
    run_id: null,
    ...overrides,
  };
}

export function serveProvisions(
  rows: ProvisionBalance[],
  { failure, gate }: { failure?: Failure; gate?: Promise<void> } = {},
): { queries: URLSearchParams[] } {
  const record = { queries: [] as URLSearchParams[] };
  server.use(
    provisionsHttp.get("/payroll/provisions", async ({ request, response }) => {
      record.queries.push(new URL(request.url).searchParams);
      if (gate) await gate;
      if (failure) return response.untyped(HttpResponse.json(failure.body, { status: failure.status }));
      return response(200).json({ data: rows });
    }),
  );
  return record;
}

export function serveStatement(
  rowsByEmployee: Record<string, StatementRow[]>,
  { failure }: { failure?: Failure } = {},
): { requests: { employeeId: string; from: string | null; to: string | null }[] } {
  const record = { requests: [] as { employeeId: string; from: string | null; to: string | null }[] };
  server.use(
    provisionsHttp.get("/payroll/provisions/{employee_id}", ({ request, params, response }) => {
      const query = new URL(request.url).searchParams;
      const from = query.get("from");
      const to = query.get("to");
      record.requests.push({ employeeId: params.employee_id, from, to });
      if (failure) return response.untyped(HttpResponse.json(failure.body, { status: failure.status }));
      const rows = (rowsByEmployee[params.employee_id] ?? []).filter(
        (row) => (from === null || row.competence >= from) && (to === null || row.competence <= to),
      );
      return response(200).json({ data: rows });
    }),
  );
  return record;
}
