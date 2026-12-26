import { useMutation, useQueryClient } from "@tanstack/react-query";

import { accountKeys, companyKeys } from "@/lib/account/keys";
import { fetchMe, type Company } from "@/lib/account/queries";
import { COMPANY_HEADER, api, dataOf } from "@/lib/api/client";
import { isApiError } from "@/lib/api/api-error";
import type { components } from "@/lib/api/schema";
import { assistantConnectionKeys } from "@/lib/assistant-connections";

export type RegisterCompanyBody = components["schemas"]["RegisterCompanyBody"];

const CONFIRMATION_RETRIES = 5;
const CONFIRMATION_RETRY_MS = 200;

function wait(milliseconds: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, milliseconds));
}

export async function registerCompany(body: RegisterCompanyBody): Promise<Company> {
  return dataOf(await api.POST("/companies", { body })).data;
}

function isNotConfirmedYet(error: unknown): boolean {
  return isApiError(error) && error.status === 403 && error.code === "forbidden";
}

export async function registerCompanyOnceConfirmed(body: RegisterCompanyBody): Promise<Company> {
  try {
    return await registerCompany(body);
  } catch (error) {
    if (!isNotConfirmedYet(error)) throw error;
    const me = await fetchMe();
    if (!me.confirmed_at) throw error;
    let last: unknown = error;
    for (let attempt = 0; attempt < CONFIRMATION_RETRIES; attempt += 1) {
      await wait(CONFIRMATION_RETRY_MS);
      try {
        return await registerCompany(body);
      } catch (retryError) {
        if (!isNotConfirmedYet(retryError)) throw retryError;
        last = retryError;
      }
    }
    throw last;
  }
}

export async function updateCompany(companyId: string, body: { name: string }): Promise<Company> {
  const result = await api.PATCH("/company", {
    params: { header: { [COMPANY_HEADER]: companyId } },
    body,
  });
  return dataOf(result).data;
}

export async function updateCompanyAssistant(companyId: string, enabled: boolean): Promise<Company> {
  const result = await api.PUT("/company/assistant", {
    params: { header: { [COMPANY_HEADER]: companyId } },
    body: { enabled },
  });
  return dataOf(result).data;
}

export async function removeCompany(companyId: string): Promise<Company> {
  const result = await api.DELETE("/company", {
    params: { header: { [COMPANY_HEADER]: companyId } },
  });
  return dataOf(result).data;
}

export async function removeMember(companyId: string, memberId: string): Promise<void> {
  await api.DELETE("/members/{id}", {
    params: { path: { id: memberId }, header: { [COMPANY_HEADER]: companyId } },
  });
}

function isForbidden(error: unknown): boolean {
  return isApiError(error) && error.status === 403;
}

export function useRegisterCompany() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerCompanyOnceConfirmed,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: accountKeys.companies() }),
  });
}

export function useUpdateCompany(companyId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: { name: string }) => updateCompany(companyId, body),
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: companyKeys.detail(companyId) }),
        queryClient.invalidateQueries({ queryKey: accountKeys.companies() }),
      ]),
    onError: (error) => {
      if (isForbidden(error)) {
        void queryClient.invalidateQueries({ queryKey: companyKeys.detail(companyId) });
      }
    },
  });
}

export function useRemoveCompany(companyId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => removeCompany(companyId),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: accountKeys.removedCompanies() });
    },
    onError: (error) => {
      if (isForbidden(error)) {
        void queryClient.invalidateQueries({ queryKey: companyKeys.detail(companyId) });
      }
    },
  });
}

export function useLeaveCompany(companyId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (memberId: string) => removeMember(companyId, memberId),
    onError: (error) => {
      if (isForbidden(error)) {
        void queryClient.invalidateQueries({ queryKey: companyKeys.detail(companyId) });
      }
    },
  });
}

export function useUpdateCompanyAssistant(companyId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (enabled: boolean) => updateCompanyAssistant(companyId, enabled),
    onSuccess: (company) => {
      queryClient.setQueryData<Company>(companyKeys.detail(companyId), (current) => ({
        ...company,
        logo: current?.logo,
      }));
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: accountKeys.companies() }),
        queryClient.invalidateQueries({ queryKey: assistantConnectionKeys.all }),
      ]);
    },
    onError: (error) => {
      if (isForbidden(error)) {
        void queryClient.invalidateQueries({ queryKey: companyKeys.detail(companyId) });
      }
    },
  });
}
