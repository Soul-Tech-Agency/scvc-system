import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { singleUpload } from "@/lib/api/upload";
import type { components } from "@/lib/api/schema";
import {
  FISCAL_PROFILE_STALE_TIME,
  fetchFiscalProfile,
  fiscalProfileKeys,
  type FiscalProfile,
} from "@/lib/records/fiscal-profile";

export type UpdateFiscalProfileBody = components["schemas"]["UpdateProfileBody"];
export type CertificateForm = components["schemas"]["CertificateForm"];

export type CertificateUpload = { file: File; password: string };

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
    await singleUpload(api.POST("/fiscal-profile/certificate", { body, bodySerializer: () => form })),
  ).data;
}

export async function setEnvironment(environment: "homologation" | "production"): Promise<FiscalProfile> {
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
