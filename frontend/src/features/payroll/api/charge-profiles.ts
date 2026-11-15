import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { dataOf } from "@/lib/api/client";

import { invalidateOnConflict } from "../lib/conflict";
import { payrollApi } from "./client";
import { invalidateDerivedFigures } from "./derived";
import { chargeProfileKeys } from "./keys";
import type { ChargeProfileData, ChargeRatesBody, CreateChargeProfileBody } from "./types";

export type ChargeProfile = ChargeProfileData;

export async function fetchChargeProfiles(signal?: AbortSignal): Promise<ChargeProfile[]> {
  return dataOf(await payrollApi.GET("/payroll/charge-profiles", { signal })).data as ChargeProfile[];
}

export async function createChargeProfile(body: CreateChargeProfileBody): Promise<ChargeProfile> {
  return dataOf(await payrollApi.POST("/payroll/charge-profiles", { body })).data as ChargeProfile;
}

export async function supersedeChargeProfile(id: string, body: ChargeRatesBody): Promise<ChargeProfile> {
  return dataOf(await payrollApi.PATCH("/payroll/charge-profiles/{id}", { params: { path: { id } }, body })).data as ChargeProfile;
}

export async function confirmChargeProfile(id: string): Promise<ChargeProfile> {
  return dataOf(await payrollApi.POST("/payroll/charge-profiles/{id}/confirm", { params: { path: { id } } })).data as ChargeProfile;
}

export function useChargeProfiles() {
  return useQuery({
    queryKey: chargeProfileKeys.list(),
    queryFn: ({ signal }) => fetchChargeProfiles(signal),
  });
}

function useProfileMutation<TVariables>(mutationFn: (variables: TVariables) => Promise<ChargeProfile>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () =>
      Promise.all([queryClient.invalidateQueries({ queryKey: chargeProfileKeys.all }), invalidateDerivedFigures(queryClient)]),
    onError: (error) => {
      refreshPermissionsOnForbidden(queryClient, error);
      invalidateOnConflict(queryClient, error, chargeProfileKeys.all);
    },
  });
}

export function useCreateChargeProfile() {
  return useProfileMutation(createChargeProfile);
}

export function useSupersedeChargeProfile() {
  return useProfileMutation(({ id, body }: { id: string; body: ChargeRatesBody }) => supersedeChargeProfile(id, body));
}

export function useConfirmChargeProfile() {
  return useProfileMutation(confirmChargeProfile);
}
