import type { operations } from "@/lib/api/schema";

export type HarvestRecordListParams = NonNullable<operations["farming_harvest_record_list"]["parameters"]["query"]>;

export type ApplicationListParams = NonNullable<operations["farming_application_list"]["parameters"]["query"]>;

export const applicationKeys = {
  all: ["field-applications"] as const,
  lists: () => [...applicationKeys.all, "list"] as const,
  list: (params: ApplicationListParams) => [...applicationKeys.lists(), params] as const,
  details: () => [...applicationKeys.all, "detail"] as const,
  detail: (id: string) => [...applicationKeys.details(), id] as const,
};

export const plantingCostKeys = {
  all: ["planting-costs"] as const,
  detail: (id: string) => [...plantingCostKeys.all, id] as const,
};

export const harvestRecordKeys = {
  all: ["harvest-records"] as const,
  lists: () => [...harvestRecordKeys.all, "list"] as const,
  list: (params: HarvestRecordListParams) => [...harvestRecordKeys.lists(), params] as const,
  details: () => [...harvestRecordKeys.all, "detail"] as const,
  detail: (id: string) => [...harvestRecordKeys.details(), id] as const,
};

export const harvestComparisonKeys = {
  all: ["harvest-comparison"] as const,
  detail: (harvestId: string) => [...harvestComparisonKeys.all, harvestId] as const,
};
