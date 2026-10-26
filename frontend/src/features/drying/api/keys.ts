import type { operations } from "@/lib/api/schema";

export type DryerListParams = NonNullable<operations["drying_dryer_list"]["parameters"]["query"]>;
export type SiloListParams = NonNullable<operations["drying_silo_list"]["parameters"]["query"]>;
export type ShiftListParams = NonNullable<operations["drying_shift_list"]["parameters"]["query"]>;
export type CostReportParams = operations["drying_cost_report"]["parameters"]["query"];

const ROOT = ["drying"] as const;

export const dryingKeys = {
  all: ROOT,
};

export const dryerKeys = {
  all: [...ROOT, "dryers"] as const,
  lists: () => [...dryerKeys.all, "list"] as const,
  list: (params: DryerListParams) => [...dryerKeys.lists(), params] as const,
};

export const siloKeys = {
  all: [...ROOT, "silos"] as const,
  lists: () => [...siloKeys.all, "list"] as const,
  list: (params: SiloListParams) => [...siloKeys.lists(), params] as const,
};

export const shiftKeys = {
  all: [...ROOT, "shifts"] as const,
  lists: () => [...shiftKeys.all, "list"] as const,
  list: (params: ShiftListParams) => [...shiftKeys.lists(), params] as const,
  details: () => [...shiftKeys.all, "detail"] as const,
  detail: (id: string) => [...shiftKeys.details(), id] as const,
};

export const costKeys = {
  all: [...ROOT, "cost"] as const,
  items: () => [...costKeys.all, "items"] as const,
  reports: () => [...costKeys.all, "report"] as const,
  report: (params: CostReportParams) => [...costKeys.reports(), params] as const,
};
