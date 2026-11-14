import type { ErrorBody } from "./types";

export type AmountsData = {
  thirteenth: number;
  thirteenth_charges: number;
  total: number;
  vacation: number;
  vacation_charges: number;
};

export type ProvisionBalanceData = {
  balance: AmountsData;
  employee_id: string;
  month: AmountsData;
};

export type ProvisionListBody = { data: ProvisionBalanceData[] };

export type StatementRowData = {
  amounts: AmountsData;
  balance: AmountsData;
  base_salary: number | null;
  competence: string;
  kind: string;
  months_counted: number;
  recorded_at: string | null;
  run_type: string | null;
  variable_average: number;
  version: number | null;
};

export type ProvisionStatementBody = { data: StatementRowData[] };

export type PendingBalanceFields = {
  employee_name: string | null;
  employee_purged: boolean;
  terminated_on: string | null;
};

export type PendingStatementFields = {
  run_id: string | null;
};

type Headers = { [name: string]: unknown };

type Params<TPath, TQuery> = [TPath] extends [never]
  ? { query: TQuery; header?: never; path?: never; cookie?: never }
  : { query: TQuery; header?: never; path: TPath; cookie?: never };

type Read<TPath, TQuery, TResponse> = {
  parameters: Params<TPath, TQuery>;
  requestBody?: never;
  responses: { 200: { headers: Headers; content: { "application/json": TResponse } } } & {
    default: { headers: Headers; content: { "application/json": ErrorBody } };
  };
};

export type ProvisionPaths = {
  "/payroll/provisions": {
    get: Read<never, { competence: string }, { data: (ProvisionBalanceData & PendingBalanceFields)[] }>;
  };
  "/payroll/provisions/{employee_id}": {
    get: Read<{ employee_id: string }, { from: string; to: string }, { data: (StatementRowData & PendingStatementFields)[] }>;
  };
};
