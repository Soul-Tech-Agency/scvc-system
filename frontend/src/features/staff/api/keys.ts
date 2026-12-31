import type { operations } from "@/lib/api/schema";

export type EmployeeListParams = NonNullable<operations["staff_employee_list"]["parameters"]["query"]>;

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
  timeClock: (id: string) => [...employeeKeys.detail(id), "time-clock"] as const,
  own: (companyId: string) => [...employeeKeys.all, "own", companyId] as const,
};

export const timeKeys = {
  all: [...ROOT, "time"] as const,
  sheets: () => [...timeKeys.all, "sheet"] as const,
  sheet: (employeeId: string, month: string) => [...timeKeys.sheets(), employeeId, month] as const,
  ownSheets: (companyId: string) => [...timeKeys.sheets(), "own", companyId] as const,
  ownSheet: (companyId: string, month: string) => [...timeKeys.ownSheets(companyId), month] as const,
  day: (date: string) => [...timeKeys.all, "day", date] as const,
  punches: (employeeId: string, date: string) => [...timeKeys.all, "punches", employeeId, date] as const,
  ownPunches: (companyId: string, date: string) => [...timeKeys.all, "punches", "own", companyId, date] as const,
  schedules: (employeeId: string) => [...timeKeys.all, "schedules", employeeId] as const,
};

export const salaryKeys = {
  all: [...ROOT, "salary"] as const,
  preview: (params: unknown) => [...salaryKeys.all, "preview", params] as const,
  launches: (employeeId: string) => [...salaryKeys.all, "launches", employeeId] as const,
  payments: (partnerId: string) => [...salaryKeys.all, "payments", partnerId] as const,
  categories: () => [...salaryKeys.all, "categories"] as const,
};

export const costCenterKeys = {
  list: () => [...ROOT, "cost-centers"] as const,
};

export const memberKeys = {
  all: [...ROOT, "members"] as const,
};
