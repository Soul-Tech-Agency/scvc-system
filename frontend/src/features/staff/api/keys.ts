import type { operations } from "@/lib/api/schema";

import type { EmploymentKind } from "./salary-types";

type ApiEmployeeListParams = NonNullable<operations["staff_employee_list"]["parameters"]["query"]>;
// `kind` also accepts `contractor` (PJ) before schema.ts knows it (see salary-types.ts).
export type EmployeeListParams = Omit<ApiEmployeeListParams, "kind"> & { kind?: EmploymentKind };

const ROOT = ["staff"] as const;

export const staffKeys = {
  all: ROOT,
};

export const employeeKeys = {
  all: [...ROOT, "employees"] as const,
  lists: () => [...employeeKeys.all, "list"] as const,
  list: (params: EmployeeListParams) => [...employeeKeys.lists(), params] as const,
  details: () => [...employeeKeys.all, "detail"] as const,
  detail: (id: string) => [...employeeKeys.details(), id] as const,
  own: (companyId: string) => [...employeeKeys.all, "own", companyId] as const,
};

export const timeKeys = {
  all: [...ROOT, "time"] as const,
  sheets: () => [...timeKeys.all, "sheet"] as const,
  sheet: (employeeId: string, month: string) => [...timeKeys.sheets(), employeeId, month] as const,
  ownSheet: (companyId: string, month: string) => [...timeKeys.sheets(), "own", companyId, month] as const,
  day: (date: string) => [...timeKeys.all, "day", date] as const,
  punches: (employeeId: string, date: string) => [...timeKeys.all, "punches", employeeId, date] as const,
  ownPunches: (companyId: string, date: string) => [...timeKeys.all, "punches", "own", companyId, date] as const,
};

export const salaryKeys = {
  all: [...ROOT, "salary"] as const,
  preview: (params: unknown) => [...salaryKeys.all, "preview", params] as const,
  launches: (employeeId: string) => [...salaryKeys.all, "launches", employeeId] as const,
  categories: () => [...salaryKeys.all, "categories"] as const,
};

export const memberKeys = {
  all: [...ROOT, "members"] as const,
};
