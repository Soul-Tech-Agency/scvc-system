import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { TASK_NOTICE_KEY } from "@/lib/records/task-notice";

import { taskKeys, tasksKeys, type MyTaskListParams, type TaskListParams, type TaskSummaryParams } from "./keys";
import { writeApi, type TaskPatchBody, type TaskWriteBody } from "./write-client";
import { toTask, toTaskPage, toTaskSummary, type Task, type TaskPage, type TaskSummary } from "./wire";

export type { SummaryRow, Task, TaskPage, TaskSummary } from "./wire";
export type TaskStatus = components["schemas"]["TaskStatusData"];
export type TaskSituation = components["schemas"]["TaskSituationData"];
export type Priority = components["schemas"]["PriorityData"];
export type Person = components["schemas"]["PersonData"];
export type Figures = components["schemas"]["FiguresData"];
export type RegisterTaskBody = TaskWriteBody;
export type UpdateTaskBody = TaskPatchBody;
export type ChangeTaskStatusBody = components["schemas"]["ChangeTaskStatusBody"];

export const MY_TASKS_PAGE_SIZE = 100;

export async function fetchTasks(params: TaskListParams, signal?: AbortSignal): Promise<TaskPage> {
  return toTaskPage(dataOf(await api.GET("/tasks", { params: { query: params }, signal })));
}

export async function fetchMyTasks(params: MyTaskListParams, signal?: AbortSignal): Promise<TaskPage> {
  return toTaskPage(dataOf(await api.GET("/tasks/mine", { params: { query: params }, signal })));
}

export async function fetchTaskSummary(params: TaskSummaryParams, signal?: AbortSignal): Promise<TaskSummary> {
  return toTaskSummary(dataOf(await api.GET("/tasks/summary", { params: { query: params }, signal })).data);
}

export async function fetchTask(id: string, signal?: AbortSignal): Promise<Task> {
  return toTask(dataOf(await api.GET("/tasks/{id}", { params: { path: { id } }, signal })).data);
}

export const REGISTER_TASK_PATH = "/tasks";

export async function registerTask(
  body: RegisterTaskBody,
  key: string,
  companyId?: string,
): Promise<{ task: Task; alreadySaved: boolean }> {
  const result = await writeApi.POST(REGISTER_TASK_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { task: toTask(dataOf(result).data), alreadySaved: result.response.status === 200 };
}

export async function updateTask(id: string, body: UpdateTaskBody): Promise<Task> {
  return toTask(dataOf(await writeApi.PATCH("/tasks/{id}", { params: { path: { id } }, body })).data);
}

export async function changeTaskStatus(id: string, body: ChangeTaskStatusBody): Promise<Task> {
  return toTask(dataOf(await api.POST("/tasks/{id}/status", { params: { path: { id } }, body })).data);
}

export async function markTaskSeen(id: string): Promise<void> {
  await api.POST("/tasks/{id}/seen", { params: { path: { id } } });
}

export function taskListQueryOptions(params: TaskListParams) {
  return queryOptions({
    queryKey: taskKeys.list(params),
    queryFn: ({ signal }) => fetchTasks(params, signal),
  });
}

export function taskQueryOptions(id: string) {
  return queryOptions({
    queryKey: taskKeys.detail(id),
    queryFn: ({ signal }) => fetchTask(id, signal),
  });
}

export function useTasks(params: TaskListParams) {
  return useQuery({ ...taskListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useMyTasks(page = 1) {
  const params = { per_page: MY_TASKS_PAGE_SIZE, ...(page > 1 ? { page } : {}) };
  return useQuery({
    queryKey: taskKeys.mine(params),
    queryFn: ({ signal }) => fetchMyTasks(params, signal),
    placeholderData: keepPreviousData,
    staleTime: 0,
    refetchOnWindowFocus: true,
  });
}

export function useTaskSummary(params: TaskSummaryParams = {}, { enabled = true } = {}) {
  return useQuery({
    queryKey: taskKeys.summary(params),
    queryFn: ({ signal }) => fetchTaskSummary(params, signal),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useTask(id: string) {
  return useQuery(taskQueryOptions(id));
}

export function useRegisterTask() {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(REGISTER_TASK_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterTaskBody & { answerLost?: boolean }) =>
      send(async (key) => refuseUnexpectedRepeat(await registerTask(body, key, companyId), answerLost)),
    onSuccess: ({ task }) => {
      queryClient.setQueryData(taskKeys.detail(task.id), task);
      return queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    },
  });
}

export function useUpdateTask(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateTaskBody) => updateTask(id, body),
    onSuccess: (task) => {
      queryClient.setQueryData(taskKeys.detail(id), task);
      return queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    },
  });
}

export function useChangeTaskStatus() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: ChangeTaskStatusBody }) => changeTaskStatus(id, body),
    onSuccess: (task) => {
      queryClient.setQueryData(taskKeys.detail(task.id), task);
      return queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    },
  });
}

export function useMarkTaskSeen() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: markTaskSeen,
    onSuccess: (_, id) => {
      queryClient.setQueryData(taskQueryOptions(id).queryKey, (task) => (task ? { ...task, is_new: false } : task));
      return Promise.all([
        queryClient.invalidateQueries({ queryKey: TASK_NOTICE_KEY }),
        queryClient.invalidateQueries({ queryKey: taskKeys.mines() }),
      ]);
    },
  });
}
