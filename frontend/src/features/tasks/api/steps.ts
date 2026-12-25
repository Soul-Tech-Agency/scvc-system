import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { taskKeys } from "./keys";
import { responsibleSchema, type Responsible } from "./people";

type TaskStepData = components["schemas"]["TaskStepData"];
type TaskStepListBody = components["schemas"]["TaskStepListBody"];

export type TaskStep = Omit<TaskStepData, "done_by"> & { done_by: Responsible | null };
export type StepChange =
  | { kind: "add"; text: string }
  | { kind: "update"; id: string; body: components["schemas"]["UpdateTaskStepBody"] }
  | { kind: "remove"; id: string };

function toSteps({ data }: TaskStepListBody): TaskStep[] {
  return data.map((step) => ({ ...step, done_by: step.done_by ? responsibleSchema.parse(step.done_by) : null }));
}

async function fetchTaskSteps(taskId: string, signal: AbortSignal): Promise<TaskStep[]> {
  return toSteps(dataOf(await api.GET("/tasks/{id}/steps", { params: { path: { id: taskId } }, signal })));
}

async function changeSteps(taskId: string, change: StepChange): Promise<TaskStep[]> {
  if (change.kind === "add") {
    return toSteps(
      dataOf(await api.POST("/tasks/{id}/steps", { params: { path: { id: taskId } }, body: { text: change.text } })),
    );
  }
  const params = { path: { id: taskId, step_id: change.id } };
  return toSteps(
    change.kind === "remove"
      ? dataOf(await api.DELETE("/tasks/{id}/steps/{step_id}", { params }))
      : dataOf(await api.PATCH("/tasks/{id}/steps/{step_id}", { params, body: change.body })),
  );
}

export function useTaskSteps(taskId: string) {
  return useQuery({
    queryKey: taskKeys.steps(taskId),
    queryFn: ({ signal }) => fetchTaskSteps(taskId, signal),
  });
}

export function useChangeSteps(taskId: string) {
  const queryClient = useQueryClient();
  const queryKey = taskKeys.steps(taskId);
  const isLast = () => queryClient.isMutating({ mutationKey: queryKey }) === 1;
  return useMutation({
    mutationKey: queryKey,
    scope: { id: queryKey.join("/") },
    mutationFn: (change: StepChange) => changeSteps(taskId, change),
    onMutate: async (change) => {
      await queryClient.cancelQueries({ queryKey });
      if (change.kind !== "update" || change.body.done === undefined) return;
      const { done } = change.body;
      queryClient.setQueryData<TaskStep[]>(queryKey, (steps) =>
        steps?.map((step) => (step.id === change.id ? { ...step, done: done === true } : step)),
      );
    },
    onSuccess: (steps) => {
      if (isLast()) queryClient.setQueryData(queryKey, steps);
    },
    onError: () => (isLast() ? queryClient.invalidateQueries({ queryKey }) : undefined),
  });
}
