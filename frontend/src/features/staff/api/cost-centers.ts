import { useQuery } from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { api, companyHeaders, dataOf } from "@/lib/api/client";

import { costCenterKeys } from "./keys";

export function useCostCenters({ enabled = true }: { enabled?: boolean } = {}) {
  const companyId = useActiveCompany()?.company.id;
  return useQuery({
    queryKey: costCenterKeys.list(),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/payroll/cost-centers", { headers: companyHeaders(companyId), signal })).data,
    enabled,
  });
}
