// Hand-written types for ADR 0015 (employee scheduled salary, Decision 8 + Erratum 1).
// TODO: replace with schema.ts after S4 (regenerate `pnpm api:types`, then delete this file's
// duplicates and re-point the imports). Until then, every shape below mirrors the ADR contract.
import type { components } from "@/lib/api/schema";

type ApiEmploymentKind = components["schemas"]["EmploymentKindData"];
type ErrorBody = components["schemas"]["ErrorBody"];
type PageMeta = components["schemas"]["PageMeta"];

/** `contractor` is the "PJ". */
export type EmploymentKind = ApiEmploymentKind | "contractor";

export type SalaryDueRule = "fifth_business_day" | "fixed_day";

/** Added to the Employee response. All `null` when not set, or when the caller lacks `employee_payment:read`. */
export type EmployeeSalaryFields = {
  /** Cents. */
  salary?: number | null;
  /** 1 to 28, PJ only. */
  pay_day?: number | null;
  salary_due_rule?: SalaryDueRule | null;
  salary_category_id?: string | null;
  salary_category_name?: string | null;
  /** `yyyy-MM`. */
  salary_starts_month?: string | null;
};

export type SalaryLaunchStatus = "pending" | "launched" | "failed" | "canceling" | "canceled" | "kept";

export type LaunchedMonth = {
  reference_month: string;
  due_on: string;
  status: SalaryLaunchStatus;
};

export type SalaryLaunch = {
  id: string;
  /** The schedule's month (the ledger key); the list is ordered by it, newest first. */
  due_month: string;
  /** The payment's month. */
  reference_month: string;
  amount: number;
  due_on: string;
  status: SalaryLaunchStatus;
  failure_code: string | null;
  failure_message: string | null;
  cancel_reason: "terminated" | "removed" | null;
  employee_payment_id: string | null;
  payment_status: "registered" | "canceled" | null;
  title_id: string | null;
  /** As finance titles: open | partial | settled. */
  title_status: string | null;
  open_amount: number | null;
  title_next_due_on: string | null;
  title_overdue: boolean | null;
  created_at: string;
};

export type SalaryLaunchesBody = { data: SalaryLaunch[]; meta: PageMeta };

export type SalaryPreviewMonth = { reference_month: string; due_on: string; overdue: boolean };
export type SalaryPreviewBody = { data: { today: string; months: SalaryPreviewMonth[] } };

export type SalaryPreviewParams = {
  kind: EmploymentKind;
  pay_day?: number;
  admitted_on: string;
  employee_id?: string;
};

export type SalaryBodyFields = {
  salary?: number;
  pay_day?: number;
  salary_category_id?: string;
};

export type Employee = Omit<components["schemas"]["EmployeeData"], "kind"> &
  EmployeeSalaryFields & { kind: EmploymentKind };

/** Register, update and terminate answers carry the months they launched or canceled. */
export type EmployeeWithLaunches = Employee & {
  launched_months?: LaunchedMonth[];
  canceled_months?: string[];
};

type Failure = { headers: { [name: string]: unknown }; content: { "application/json": ErrorBody } };
type Success<T> = { headers: { [name: string]: unknown }; content: { "application/json": T } };
type Params<TQuery, TPath> = {
  query?: TQuery;
  header?: { "X-Company-Id"?: components["parameters"]["XCompanyId"] };
  path?: TPath;
  cookie?: never;
};

/** Shaped like openapi-typescript's `paths`, so the typed client and the MSW helper accept it. */
export interface SalaryPaths {
  "/employees/salary-preview": {
    parameters: { query?: never; header?: never; path?: never; cookie?: never };
    get: {
      parameters: Params<SalaryPreviewParams, never>;
      requestBody?: never;
      responses: { 200: Success<SalaryPreviewBody>; 403: Failure; 422: Failure };
    };
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  "/employees/{id}/salary-launches": {
    parameters: { query?: never; header?: never; path?: never; cookie?: never };
    get: {
      parameters: Params<{ page?: number; per_page?: number }, { id: string }>;
      requestBody?: never;
      responses: { 200: Success<SalaryLaunchesBody>; 403: Failure; 404: Failure };
    };
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
}
