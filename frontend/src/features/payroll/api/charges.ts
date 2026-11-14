import { useQuery } from "@tanstack/react-query";

import { dataOf } from "@/lib/api/client";

import { payrollApi } from "./client";
import { chargeKeys } from "./keys";
import type { ChargesData } from "./types";

export async function fetchCharges(competence: string, signal?: AbortSignal): Promise<ChargesData> {
  return dataOf(await payrollApi.GET("/payroll/charges", { params: { query: { competence } }, signal })).data as ChargesData;
}

export function useCharges(competence: string) {
  return useQuery({
    queryKey: chargeKeys.month(competence),
    queryFn: ({ signal }) => fetchCharges(competence, signal),
  });
}
