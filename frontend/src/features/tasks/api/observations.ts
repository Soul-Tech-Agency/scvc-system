import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { typed, type PersonRef, type Responsible } from "./people";
import { observationKeys, tasksKeys, type ObservationListParams } from "./keys";

type ObservationData = components["schemas"]["ObservationData"];
type SchemaOpenedTask = components["schemas"]["OpenedTaskData"];
export type OpenedTask = Omit<SchemaOpenedTask, "responsibles"> & { responsibles: Responsible[]; caller_is_responsible?: boolean };
export type Observation = Omit<ObservationData, "opened_task"> & { opened_task: OpenedTask | null };
export type ObservationPage = Omit<components["schemas"]["ObservationListBody"], "data"> & { data: Observation[] };
export type ObservationSituation = components["schemas"]["ObservationSituationData"];
export type RecordKind = components["schemas"]["RecordKindData"];
type SchemaRegisterBody = components["schemas"]["RegisterObservationBody"];
type SchemaUpdateBody = components["schemas"]["UpdateObservationBody"];
type SchemaActionBody = components["schemas"]["ActionBody"];
export type ActionBody = Omit<SchemaActionBody, "responsible_ids"> & { responsibles: PersonRef[] };
export type RegisterObservationBody = Omit<SchemaRegisterBody, "action"> & { action?: ActionBody };
export type UpdateObservationBody = Omit<SchemaUpdateBody, "action"> & { action?: ActionBody };

export async function fetchObservations(params: ObservationListParams, signal?: AbortSignal): Promise<ObservationPage> {
  return typed<ObservationPage>(dataOf(await api.GET("/observations", { params: { query: params }, signal })));
}

export async function fetchObservation(id: string, signal?: AbortSignal): Promise<Observation> {
  return typed<Observation>(dataOf(await api.GET("/observations/{id}", { params: { path: { id } }, signal })).data);
}

export async function registerObservation(body: RegisterObservationBody): Promise<Observation> {
  return typed<Observation>(dataOf(await api.POST("/observations", { body: typed<SchemaRegisterBody>(body) })).data);
}

export async function updateObservation(id: string, body: UpdateObservationBody): Promise<Observation> {
  return typed<Observation>(dataOf(await api.PATCH("/observations/{id}", { params: { path: { id } }, body: typed<SchemaUpdateBody>(body) })).data);
}

export function observationListQueryOptions(params: ObservationListParams) {
  return queryOptions({
    queryKey: observationKeys.list(params),
    queryFn: ({ signal }) => fetchObservations(params, signal),
  });
}

export function useObservations(params: ObservationListParams, { enabled = true } = {}) {
  return useQuery({ ...observationListQueryOptions(params), placeholderData: keepPreviousData, enabled });
}

export function useObservation(id: string) {
  return useQuery({
    queryKey: observationKeys.detail(id),
    queryFn: ({ signal }) => fetchObservation(id, signal),
  });
}

export function useRegisterObservation() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerObservation,
    onSuccess: (observation) => {
      queryClient.setQueryData(observationKeys.detail(observation.id), observation);
      return queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    },
  });
}

export function useUpdateObservation(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateObservationBody) => updateObservation(id, body),
    onSuccess: (observation) => {
      queryClient.setQueryData(observationKeys.detail(id), observation);
      return queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    },
  });
}
