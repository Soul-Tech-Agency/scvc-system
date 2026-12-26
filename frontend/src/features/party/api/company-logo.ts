import { queryOptions, useMutation, useQueryClient } from "@tanstack/react-query";

import { accountKeys, companyKeys } from "@/lib/account/keys";
import { fetchCompany, type Company } from "@/lib/account/queries";
import { BUSY_CODE, isApiError } from "@/lib/api/api-error";
import { COMPANY_HEADER, api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { uploadWithProgress, type UploadProgress } from "@/lib/api/upload";

export type CompanyLogo = components["schemas"]["CompanyLogoData"];
type CompanyLogoBody = components["schemas"]["CompanyLogoBody"];

export type SentLogo = { file: File; onProgress: (progress: UploadProgress) => void };
export type LogoOutcome = "answered" | "found";

export async function fetchCompanyLogo(companyId: string, signal?: AbortSignal): Promise<Blob> {
  const result = await api.GET("/company/logo", {
    params: { header: { [COMPANY_HEADER]: companyId } },
    parseAs: "blob",
    signal,
  });
  return dataOf(result);
}

export function companyLogoQueryOptions(companyId: string, updatedAt: string) {
  return queryOptions({
    queryKey: ["company-logo", companyId, updatedAt] as const,
    queryFn: ({ signal }) => fetchCompanyLogo(companyId, signal),
  });
}

function mayHaveBeenDone(error: unknown): boolean {
  if (!isApiError(error)) return true;
  return error.status === 0 || error.status === 404 || (error.status >= 500 && error.code !== BUSY_CODE);
}

function useLogoMutation<T>(
  companyId: string,
  send: (variables: T) => Promise<CompanyLogo | null>,
  wasDone: (saved: CompanyLogo | null) => boolean,
) {
  const queryClient = useQueryClient();
  const detail = companyKeys.detail(companyId);

  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: detail });
    void queryClient.invalidateQueries({ queryKey: accountKeys.companies() });
  };

  return useMutation({
    mutationFn: async (variables: T): Promise<LogoOutcome> => {
      try {
        const logo = await send(variables);
        await queryClient.cancelQueries({ queryKey: detail });
        queryClient.setQueryData<Company>(detail, (company) => company && { ...company, logo });
        refresh();
        return "answered";
      } catch (error) {
        if (isApiError(error) && error.status === 403) void queryClient.invalidateQueries({ queryKey: detail });
        if (!mayHaveBeenDone(error)) throw error;
        const company = await fetchCompany(companyId).catch(() => null);
        if (!company) throw error;
        queryClient.setQueryData<Company>(detail, company);
        if (!wasDone(company.logo ?? null)) throw error;
        refresh();
        return "found";
      }
    },
  });
}

export function useSetCompanyLogo(companyId: string, present: CompanyLogo | null) {
  return useLogoMutation(
    companyId,
    async ({ file, onProgress }: SentLogo) => {
      const body = await uploadWithProgress<CompanyLogoBody>("/company/logo", file, {
        method: "PUT",
        companyId,
        onProgress,
      });
      return body.data;
    },
    (saved) => saved !== null && saved.updated_at !== present?.updated_at,
  );
}

export function useRemoveCompanyLogo(companyId: string) {
  return useLogoMutation<void>(
    companyId,
    async () => {
      await api.DELETE("/company/logo", { params: { header: { [COMPANY_HEADER]: companyId } } });
      return null;
    },
    (saved) => saved === null,
  );
}
