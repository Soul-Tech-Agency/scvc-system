import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { taskKeys } from "./keys";
import { responsibleSchema, type Responsible } from "./people";
import { useSendOnce, type SendOnce } from "./send-once";

const STEPS_PATH = "/tasks/{id}/steps";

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

function moved(steps: TaskStep[], id: string, position: number): TaskStep[] {
  const others = steps.filter((step) => step.id !== id);
  return [...others.slice(0, position - 1), ...steps.filter((step) => step.id === id), ...others.slice(position - 1)];
}

async function fetchTaskSteps(taskId: string, signal: AbortSignal): Promise<TaskStep[]> {
  return toSteps(dataOf(await api.GET(STEPS_PATH, { params: { path: { id: taskId } }, signal })));
}

async function changeSteps(taskId: string, change: StepChange, sendOnce: SendOnce): Promise<TaskStep[]> {
  if (change.kind === "add") {
    const { text } = change;
    const { body } = await sendOnce(text, async (header) => {
      const result = await api.POST(STEPS_PATH, { params: { path: { id: taskId }, header }, body: { text } });
      return { body: dataOf(result), alreadySaved: result.response.status === 200 };
    });
    return toSteps(body);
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
  const { sendOnce, registerAsNew } = useSendOnce(STEPS_PATH, taskId);
  const isLast = () => queryClient.isMutating({ mutationKey: queryKey }) === 1;
  const change = useMutation({
    mutationKey: queryKey,
    scope: { id: queryKey.join("/") },
    mutationFn: (change: StepChange) => changeSteps(taskId, change, sendOnce),
    onMutate: async (change) => {
      await queryClient.cancelQueries({ queryKey });
      if (change.kind !== "update") return;
      const { done, position } = change.body;
      queryClient.setQueryData<TaskStep[]>(queryKey, (steps) => {
        if (!steps) return steps;
        if (position) return moved(steps, change.id, position);
        return typeof done === "boolean" ? steps.map((step) => (step.id === change.id ? { ...step, done } : step)) : steps;
      });
    },
    onSuccess: (steps) => {
      if (isLast()) queryClient.setQueryData(queryKey, steps);
    },
    onError: () => (isLast() ? queryClient.invalidateQueries({ queryKey }) : undefined),
  });
  return { change, registerAsNew };
}
