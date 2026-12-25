import { queryOptions, useQuery } from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { api, dataOf } from "@/lib/api/client";
import type { CompanyKind, NavItem } from "@/lib/navigation";
import { permissionsForKind, type ImpliedPermissions } from "@/lib/permissions";

export const permissionCatalogKeys = {
  all: ["permissions"] as const,
};

export const PERMISSION_CATALOG_STALE_TIME = 60 * 60 * 1000;

export type PermissionCatalog = {
  data: string[];
  implied: ImpliedPermissions;
  not_configured: readonly string[];
};

export async function fetchPermissionCatalog(signal?: AbortSignal): Promise<PermissionCatalog> {
  const body: Partial<PermissionCatalog> & { data: string[] } = dataOf(
    await api.GET("/permissions", { signal }),
  );
  return { data: body.data, implied: body.implied ?? {}, not_configured: body.not_configured ?? [] };
}

export function permissionCatalogQueryOptions() {
  return queryOptions({
    queryKey: permissionCatalogKeys.all,
    queryFn: ({ signal }) => fetchPermissionCatalog(signal),
    staleTime: PERMISSION_CATALOG_STALE_TIME,
  });
}

export function usePermissionCatalog(kind?: CompanyKind, held: readonly string[] = []) {
  const activeKind = useActiveCompany()?.company.kind;
  const companyKind = kind ?? activeKind;
  return useQuery({
    ...permissionCatalogQueryOptions(),
    select: (catalog) =>
      companyKind ? { ...catalog, data: permissionsForKind(catalog.data, companyKind, held) } : catalog,
  });
}

export function useNavCatalog(gated: readonly NavItem[]) {
  const enabled = gated.length > 0;
  const query = useQuery({ ...permissionCatalogQueryOptions(), enabled });
  return {
    catalog: query.data?.data ?? null,
    isSettled: !enabled || query.isSuccess || query.isError,
  };
}
