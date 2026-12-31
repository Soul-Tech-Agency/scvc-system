import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { farmExitKeys, fetchFarmExits, type FarmExitsParams } from "@/lib/records/farm-exits";

export function useFarmExits(params: FarmExitsParams) {
  return useQuery({
    queryKey: farmExitKeys.list(params),
    queryFn: ({ signal }) => fetchFarmExits(params, signal),
    placeholderData: keepPreviousData,
  });
}
