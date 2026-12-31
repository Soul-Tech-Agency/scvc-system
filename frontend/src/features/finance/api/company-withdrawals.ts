import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { companyWithdrawalKeys, type CompanyWithdrawalListParams } from "./keys";

export type CompanyWithdrawal = components["schemas"]["CompanyWithdrawalData"];
export type CompanyWithdrawalPage = components["schemas"]["CompanyWithdrawalListBody"];
export type CompanyWithdrawalTotals = components["schemas"]["CompanyWithdrawalTotals"];
export type UpdateCompanyWithdrawalBody = components["schemas"]["UpdateCompanyWithdrawalBody"];

export async function fetchCompanyWithdrawals(
  params: CompanyWithdrawalListParams,
  signal?: AbortSignal,
): Promise<CompanyWithdrawalPage> {
  return dataOf(await api.GET("/company-withdrawals", { params: { query: params }, signal }));
}

export async function updateCompanyWithdrawal(
  id: string,
  body: UpdateCompanyWithdrawalBody,
): Promise<CompanyWithdrawal> {
  return dataOf(await api.PATCH("/company-withdrawals/{id}", { params: { path: { id } }, body })).data;
}

export function companyWithdrawalListQueryOptions(params: CompanyWithdrawalListParams) {
  return queryOptions({
    queryKey: companyWithdrawalKeys.list(params),
    queryFn: ({ signal }) => fetchCompanyWithdrawals(params, signal),
  });
}

export function useCompanyWithdrawals(params: CompanyWithdrawalListParams) {
  return useQuery({ ...companyWithdrawalListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useHasCompanyWithdrawal(movementId: string, { enabled }: { enabled: boolean }): boolean {
  const rows = useQuery({
    ...companyWithdrawalListQueryOptions({ movement_id: movementId, page: 1, per_page: 1 }),
    enabled,
  });
  return (rows.data?.data.length ?? 0) > 0;
}

export function useUpdateCompanyWithdrawal() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, ...body }: UpdateCompanyWithdrawalBody & { id: string }) => updateCompanyWithdrawal(id, body),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: companyWithdrawalKeys.all }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
