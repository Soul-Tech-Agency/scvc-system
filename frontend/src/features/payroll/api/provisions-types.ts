import type { components, operations } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type AmountsData = Schemas["AmountsData"];
export type ProvisionBalanceData = Schemas["ProvisionBalanceData"];
export type StatementRowData = Schemas["StatementRowData"];

export type PendingBalanceFields = {
  employee_name: string | null;
  employee_purged: boolean;
  terminated_on: string | null;
};

export type PendingStatementFields = {
  run_id: string | null;
};

type WithData<TOperation extends { responses: object }, TRow> = Omit<TOperation, "responses"> & {
  responses: Omit<TOperation["responses"], 200> & {
    200: { headers: { [name: string]: unknown }; content: { "application/json": { data: TRow[] } } };
  };
};

export type ProvisionPaths = {
  "/payroll/provisions": {
    get: WithData<operations["payroll_provision_list"], ProvisionBalanceData & PendingBalanceFields>;
  };
  "/payroll/provisions/{employee_id}": {
    get: WithData<operations["payroll_provision_statement"], StatementRowData & PendingStatementFields>;
  };
};
