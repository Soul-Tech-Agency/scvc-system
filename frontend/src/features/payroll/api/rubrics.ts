import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { dataOf } from "@/lib/api/client";

import { invalidateOnConflict } from "../lib/conflict";
import { payrollApi } from "./client";
import { rubricKeys } from "./keys";
import type { RegisterRubricBody, RubricData, UpdateRubricBody } from "./types";

export type Rubric = RubricData;

export async function fetchRubrics(signal?: AbortSignal): Promise<Rubric[]> {
  return dataOf(await payrollApi.GET("/payroll/rubrics", { params: { query: { include_inactive: true } }, signal })).data as Rubric[];
}

export async function registerRubric(body: RegisterRubricBody): Promise<Rubric> {
  return dataOf(await payrollApi.POST("/payroll/rubrics", { body })).data as Rubric;
}

export async function updateRubric(id: string, body: UpdateRubricBody): Promise<Rubric> {
  return dataOf(await payrollApi.PATCH("/payroll/rubrics/{id}", { params: { path: { id } }, body })).data as Rubric;
}

export async function setRubricActive(rubric: Pick<Rubric, "id" | "version">, active: boolean): Promise<Rubric> {
  const options = { params: { path: { id: rubric.id } }, body: { version: rubric.version } };
  const result = active
    ? await payrollApi.POST("/payroll/rubrics/{id}/reactivate", options)
    : await payrollApi.POST("/payroll/rubrics/{id}/deactivate", options);
  return dataOf(result).data as Rubric;
}

export function useRubrics({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: rubricKeys.list(),
    queryFn: ({ signal }) => fetchRubrics(signal),
    enabled,
  });
}

function useRubricMutation<TVariables>(mutationFn: (variables: TVariables) => Promise<Rubric>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: rubricKeys.all }),
    onError: (error) => {
      refreshPermissionsOnForbidden(queryClient, error);
      invalidateOnConflict(queryClient, error, rubricKeys.all);
    },
  });
}

export function useRegisterRubric() {
  return useRubricMutation(registerRubric);
}

export function useUpdateRubric() {
  return useRubricMutation(({ id, body }: { id: string; body: UpdateRubricBody }) => updateRubric(id, body));
}

export function useSetRubricActive() {
  return useRubricMutation(({ rubric, active }: { rubric: Rubric; active: boolean }) => setRubricActive(rubric, active));
}
