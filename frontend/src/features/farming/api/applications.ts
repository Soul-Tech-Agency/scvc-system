import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { movementKeys } from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";

import { applicationKeys, plantingCostKeys, type ApplicationListParams } from "./keys";

export type Application = components["schemas"]["ApplicationData"];
export type ApplicationItem = components["schemas"]["ApplicationItemData"];
export type ApplicationPage = components["schemas"]["ApplicationListBody"];
export type ApplicationStatus = Application["stock_status"];
export type RegisterApplicationBody = components["schemas"]["RegisterApplicationBody"];

export async function fetchApplications(params: ApplicationListParams, signal?: AbortSignal): Promise<ApplicationPage> {
  return dataOf(await api.GET("/field-applications", { params: { query: params }, signal }));
}

export async function fetchApplication(id: string, signal?: AbortSignal): Promise<Application> {
  return dataOf(await api.GET("/field-applications/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerApplication(body: RegisterApplicationBody): Promise<Application> {
  return dataOf(await api.POST("/field-applications", { body })).data;
}

export async function resendApplication(id: string): Promise<Application> {
  return dataOf(await api.POST("/field-applications/{id}/resend", { params: { path: { id } } })).data;
}

export async function cancelApplication(id: string): Promise<Application> {
  return dataOf(await api.POST("/field-applications/{id}/cancel", { params: { path: { id } } })).data;
}

export function applicationListQueryOptions(params: ApplicationListParams) {
  return queryOptions({
    queryKey: applicationKeys.list(params),
    queryFn: ({ signal }) => fetchApplications(params, signal),
  });
}

export function applicationQueryOptions(id: string) {
  return queryOptions({
    queryKey: applicationKeys.detail(id),
    queryFn: ({ signal }) => fetchApplication(id, signal),
  });
}

export function useApplications(params: ApplicationListParams, enabled = true) {
  return useQuery({ ...applicationListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function useRejectedCount() {
  return useQuery(applicationListQueryOptions({ stock_status: "rejected", per_page: 1 }));
}

function useApplicationMutation(mutationFn: (input: string) => Promise<Application>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: (application) => {
      queryClient.setQueryData(applicationKeys.detail(application.id), application);
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: applicationKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: plantingCostKeys.all }),
        queryClient.invalidateQueries({ queryKey: movementKeys.all }),
        queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
      ]);
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useResendApplication() {
  return useApplicationMutation(resendApplication);
}

export function useCancelApplication() {
  return useApplicationMutation(cancelApplication);
}

export function useRegisterApplication() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerApplication,
    onSuccess: (application) => {
      queryClient.setQueryData(applicationKeys.detail(application.id), application);
      return queryClient.invalidateQueries({ queryKey: applicationKeys.lists() });
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}
