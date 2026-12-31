import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { dataOf } from "@/lib/api/client";

import { payrollApi } from "./client";
import { payrollKeys, guideKeys } from "./keys";
import type {
  GuidePayableData,
  RecordGuideBody,
  RegisterRevenueCodeBody,
  RevenueCodeData,
  UpdateGuideBody,
} from "./types";

export async function fetchGuidePayables(competence: string, signal?: AbortSignal): Promise<GuidePayableData[]> {
  return dataOf(await payrollApi.GET("/payroll/guides/payables", { params: { query: { competence } }, signal })).data;
}

export async function fetchRevenueCodes(signal?: AbortSignal): Promise<RevenueCodeData[]> {
  return dataOf(await payrollApi.GET("/payroll/revenue-codes", { signal })).data as RevenueCodeData[];
}

export async function registerRevenueCode(body: RegisterRevenueCodeBody): Promise<RevenueCodeData> {
  return dataOf(await payrollApi.POST("/payroll/revenue-codes", { body })).data as RevenueCodeData;
}

export type SaveGuide = { id: null; body: RecordGuideBody } | { id: string; body: UpdateGuideBody };

export async function saveGuide(guide: SaveGuide): Promise<void> {
  if (guide.id === null) await payrollApi.POST("/payroll/guides", { body: guide.body });
  else await payrollApi.PATCH("/payroll/guides/{id}", { params: { path: { id: guide.id } }, body: guide.body });
}

export async function removeGuide({ id, version }: { id: string; version: number }): Promise<void> {
  await payrollApi.DELETE("/payroll/guides/{id}", { params: { path: { id }, query: { version } } });
}

export function useGuidePayables(competence: string) {
  return useQuery({
    queryKey: guideKeys.payables(competence),
    queryFn: ({ signal }) => fetchGuidePayables(competence, signal),
  });
}

export function useRevenueCodes() {
  return useQuery({ queryKey: guideKeys.codes(), queryFn: ({ signal }) => fetchRevenueCodes(signal) });
}

function useGuideMutation<TVariables, TData>(mutationFn: (variables: TVariables) => Promise<TData>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: payrollKeys.all }),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useSaveGuide() {
  return useGuideMutation(saveGuide);
}

export function useRemoveGuide() {
  return useGuideMutation(removeGuide);
}

export function useRegisterRevenueCode() {
  return useGuideMutation(registerRevenueCode);
}
