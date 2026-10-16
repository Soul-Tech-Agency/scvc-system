import { queryOptions, useQuery } from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { api, dataOf } from "@/lib/api/client";
import type { CompanyKind } from "@/lib/navigation";
import { permissionsForKind } from "@/lib/permissions";

export const permissionCatalogKeys = {
  all: ["permissions"] as const,
};

export async function fetchPermissionCatalog(signal?: AbortSignal): Promise<string[]> {
  return dataOf(await api.GET("/permissions", { signal })).data;
}

export function permissionCatalogQueryOptions() {
  return queryOptions({
    queryKey: permissionCatalogKeys.all,
    queryFn: ({ signal }) => fetchPermissionCatalog(signal),
  });
}

export function usePermissionCatalog(kind?: CompanyKind) {
  const activeKind = useActiveCompany()?.company.kind;
  const companyKind = kind ?? activeKind;
  return useQuery({
    ...permissionCatalogQueryOptions(),
    select: (catalog) => (companyKind ? permissionsForKind(catalog, companyKind) : catalog),
  });
}
