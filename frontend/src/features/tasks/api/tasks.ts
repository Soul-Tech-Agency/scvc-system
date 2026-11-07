import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

import { taskKeys, tasksKeys, type MyTaskListParams, type TaskListParams, type TaskSummaryParams } from "./keys";
import { typed, type PersonRef, type Responsible } from "./people";

type TaskData = components["schemas"]["TaskData"];
type SchemaSummary = components["schemas"]["TaskSummaryData"];
type SchemaRegisterBody = components["schemas"]["RegisterTaskBody"];
type SchemaListParams = NonNullable<operations["tasks_task_list"]["parameters"]["query"]>;
type SchemaUpdateBody = components["schemas"]["UpdateTaskBody"];

export type Task = Omit<TaskData, "responsibles"> & { responsibles: Responsible[]; caller_is_responsible: boolean };
export type TaskPage = Omit<components["schemas"]["TaskListBody"], "data"> & { data: Task[] };
export type TaskStatus = components["schemas"]["TaskStatusData"];
export type TaskSituation = components["schemas"]["TaskSituationData"];
export type Priority = components["schemas"]["PriorityData"];
export type Person = components["schemas"]["PersonData"];
export type SummaryRow = Omit<SchemaSummary["responsibles"][number], "user_id"> & Responsible;
export type TaskSummary = Omit<SchemaSummary, "responsibles"> & { responsibles: SummaryRow[] };
export type Figures = components["schemas"]["FiguresData"];
export type RegisterTaskBody = Omit<SchemaRegisterBody, "responsible_ids"> & { responsibles: PersonRef[] };
export type UpdateTaskBody = Omit<SchemaUpdateBody, "responsible_ids"> & { responsibles?: PersonRef[] };
export type ChangeTaskStatusBody = components["schemas"]["ChangeTaskStatusBody"];

export const MY_TASKS_PAGE_SIZE = 100;

export async function fetchTasks(params: TaskListParams, signal?: AbortSignal): Promise<TaskPage> {
  return typed<TaskPage>(dataOf(await api.GET("/tasks", { params: { query: typed<SchemaListParams>(params) }, signal })));
}

export async function fetchMyTasks(params: MyTaskListParams, signal?: AbortSignal): Promise<TaskPage> {
  return typed<TaskPage>(dataOf(await api.GET("/tasks/mine", { params: { query: params }, signal })));
}

export async function fetchTaskSummary(params: TaskSummaryParams, signal?: AbortSignal): Promise<TaskSummary> {
  return typed<TaskSummary>(dataOf(await api.GET("/tasks/summary", { params: { query: params }, signal })).data);
}

export async function fetchTask(id: string, signal?: AbortSignal): Promise<Task> {
  return typed<Task>(dataOf(await api.GET("/tasks/{id}", { params: { path: { id } }, signal })).data);
}

export async function registerTask(body: RegisterTaskBody): Promise<Task> {
  return typed<Task>(dataOf(await api.POST("/tasks", { body: typed<SchemaRegisterBody>(body) })).data);
}

export async function updateTask(id: string, body: UpdateTaskBody): Promise<Task> {
  return typed<Task>(dataOf(await api.PATCH("/tasks/{id}", { params: { path: { id } }, body: typed<SchemaUpdateBody>(body) })).data);
}

export async function changeTaskStatus(id: string, body: ChangeTaskStatusBody): Promise<Task> {
  return typed<Task>(dataOf(await api.POST("/tasks/{id}/status", { params: { path: { id } }, body })).data);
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
  return useMutation({
    mutationFn: registerTask,
    onSuccess: (task) => {
      queryClient.setQueryData(taskKeys.detail(task.id), task);
      return queryClient.invalidateQueries({ queryKey: tasksKeys.all });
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
