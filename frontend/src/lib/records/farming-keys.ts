import type { operations } from "@/lib/api/schema";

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
