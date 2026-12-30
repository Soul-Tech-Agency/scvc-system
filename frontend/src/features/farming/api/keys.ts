import type { operations } from "@/lib/api/schema";

export { applicationKeys, plantingCostKeys, type ApplicationListParams } from "@/lib/records/farming-keys";

export type HarvestRecordListParams = NonNullable<operations["farming_harvest_record_list"]["parameters"]["query"]>;

export type GrainMerchantTicketParams = operations["farming_grain_merchant_ticket_list"]["parameters"]["query"];

export type MachineListParams = NonNullable<operations["farming_machine_list"]["parameters"]["query"]>;

export const machineKeys = {
  all: ["machines"] as const,
  list: (params: MachineListParams) => [...machineKeys.all, "list", params] as const,
};

export const harvestRecordKeys = {
  all: ["harvest-records"] as const,
  lists: () => [...harvestRecordKeys.all, "list"] as const,
  list: (params: HarvestRecordListParams) => [...harvestRecordKeys.lists(), params] as const,
  details: () => [...harvestRecordKeys.all, "detail"] as const,
  detail: (id: string) => [...harvestRecordKeys.details(), id] as const,
  merchantTickets: () => [...harvestRecordKeys.all, "grain-merchant-tickets"] as const,
  merchantTicketList: (params: GrainMerchantTicketParams) =>
    [...harvestRecordKeys.merchantTickets(), params] as const,
};

export const harvestComparisonKeys = {
  all: ["harvest-comparison"] as const,
  detail: (harvestId: string) => [...harvestComparisonKeys.all, harvestId] as const,
};
