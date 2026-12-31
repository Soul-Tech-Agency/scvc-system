import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import { observationKeys, tasksKeys, type ObservationListParams } from "./keys";
import { toObservation, toObservationPage, type Observation, type ObservationPage } from "./wire";
import { writeApi, type ActionWriteBody, type ObservationPatchBody, type ObservationWriteBody } from "./write-client";

export type { Observation, ObservationPage, OpenedTask } from "./wire";
export type ObservationSituation = components["schemas"]["ObservationSituationData"];
export type RecordKind = components["schemas"]["RecordKindData"];
export type ActionBody = ActionWriteBody;
export type RegisterObservationBody = ObservationWriteBody;
export type UpdateObservationBody = ObservationPatchBody;

export async function fetchObservations(params: ObservationListParams, signal?: AbortSignal): Promise<ObservationPage> {
  return toObservationPage(dataOf(await api.GET("/observations", { params: { query: params }, signal })));
}

export async function fetchObservation(id: string, signal?: AbortSignal): Promise<Observation> {
  return toObservation(dataOf(await api.GET("/observations/{id}", { params: { path: { id } }, signal })).data);
}

export const REGISTER_OBSERVATION_PATH = "/observations";

export async function registerObservation(
  body: RegisterObservationBody,
  key: string,
  companyId?: string,
): Promise<{ observation: Observation; alreadySaved: boolean }> {
  const result = await writeApi.POST(REGISTER_OBSERVATION_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { observation: toObservation(dataOf(result).data), alreadySaved: result.response.status === 200 };
}

export async function updateObservation(id: string, body: UpdateObservationBody): Promise<Observation> {
  return toObservation(dataOf(await writeApi.PATCH("/observations/{id}", { params: { path: { id } }, body })).data);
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

export function useRegisterObservation(recordId?: string) {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_OBSERVATION_PATH, recordId);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterObservationBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerObservation(body, key, companyId), answerLost)),
    onSuccess: ({ observation }) => {
      queryClient.setQueryData(observationKeys.detail(observation.id), observation);
      return queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void queryClient.invalidateQueries({ queryKey: tasksKeys.all });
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
