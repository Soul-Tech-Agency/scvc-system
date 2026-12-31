import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { operations } from "@/lib/api/schema";

export type MachineListParams = NonNullable<operations["farming_machine_list"]["parameters"]["query"]>;

export const MACHINE_PICKER_PAGE_SIZE = 100;

export const machineKeys = {
  all: ["machines"] as const,
  list: (params: MachineListParams) => [...machineKeys.all, "list", params] as const,
};

export function machineListQueryOptions(params: MachineListParams) {
  return queryOptions({
    queryKey: machineKeys.list(params),
    queryFn: async ({ signal }) => dataOf(await api.GET("/machines", { params: { query: params }, signal })),
  });
}
