import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import {
  FISCAL_PROFILE_STALE_TIME,
  fetchFiscalProfile,
  fiscalProfileKeys,
  type FiscalProfile,
} from "@/lib/records/fiscal-profile";
import { fetchInvoices, invoiceKeys, type InvoiceListParams } from "@/lib/records/invoices";

export type UpdateFiscalProfileBody = components["schemas"]["UpdateProfileBody"];
export type CertificateForm = components["schemas"]["CertificateForm"];

export type CertificateUpload = { file: File; password: string };

export const ISSUED_TOTAL_PARAMS: InvoiceListParams = { direction: "issued", per_page: 1 };

export async function updateFiscalProfile(body: UpdateFiscalProfileBody): Promise<FiscalProfile> {
  return dataOf(await api.PATCH("/fiscal-profile", { body })).data;
}

export function certificateFormData({ file, password }: CertificateUpload): FormData {
  const form = new FormData();
  form.append("file", file, file.name);
  form.append("password", password);
  return form;
}

export async function setCertificate(upload: CertificateUpload): Promise<FiscalProfile> {
  const form = certificateFormData(upload);
  const body: CertificateForm = { file: upload.file.name, password: upload.password };
  return dataOf(
    await api.POST("/fiscal-profile/certificate", { body, bodySerializer: () => form }),
  ).data;
}

export async function setEnvironment(environment: "production"): Promise<FiscalProfile> {
  return dataOf(await api.POST("/fiscal-profile/environment", { body: { environment } })).data;
}

export function useFiscalProfile({ enabled = true } = {}) {
  return useQuery({
    queryKey: fiscalProfileKeys.detail(),
    queryFn: ({ signal }) => fetchFiscalProfile({ signal }),
    staleTime: FISCAL_PROFILE_STALE_TIME,
    retry: false,
    enabled,
  });
}

export function useIssuedInvoiceTotal({ enabled = true } = {}) {
  return useQuery({
    queryKey: invoiceKeys.list(ISSUED_TOTAL_PARAMS),
    queryFn: ({ signal }) => fetchInvoices(ISSUED_TOTAL_PARAMS, signal),
    select: (page) => page.meta.total,
    enabled,
  });
}

function useProfileMutation<TVariables>(mutationFn: (variables: TVariables) => Promise<FiscalProfile>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: (profile) => {
      queryClient.setQueryData(fiscalProfileKeys.detail(), profile);
      return queryClient.invalidateQueries({ queryKey: fiscalProfileKeys.all });
    },
  });
}

export function useUpdateFiscalProfile() {
  return useProfileMutation(updateFiscalProfile);
}

export function useSetCertificate() {
  return useProfileMutation(setCertificate);
}

export function useSetEnvironment() {
  return useProfileMutation(setEnvironment);
}
