import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { taskKeys, tasksKeys, type MyTaskListParams, type TaskListParams, type TaskSummaryParams } from "./keys";

export type Task = components["schemas"]["TaskData"];
export type TaskPage = components["schemas"]["TaskListBody"];
export type TaskStatus = components["schemas"]["TaskStatusData"];
export type TaskSituation = components["schemas"]["TaskSituationData"];
export type Priority = components["schemas"]["PriorityData"];
export type Person = components["schemas"]["PersonData"];
export type TaskSummary = components["schemas"]["TaskSummaryData"];
export type Figures = components["schemas"]["FiguresData"];
export type RegisterTaskBody = components["schemas"]["RegisterTaskBody"];
export type UpdateTaskBody = components["schemas"]["UpdateTaskBody"];
export type ChangeTaskStatusBody = components["schemas"]["ChangeTaskStatusBody"];

export const MY_TASKS_PAGE_SIZE = 100;

export async function fetchTasks(params: TaskListParams, signal?: AbortSignal): Promise<TaskPage> {
  return dataOf(await api.GET("/tasks", { params: { query: params }, signal }));
}

export async function fetchMyTasks(params: MyTaskListParams, signal?: AbortSignal): Promise<TaskPage> {
  return dataOf(await api.GET("/tasks/mine", { params: { query: params }, signal }));
}

export async function fetchTaskSummary(params: TaskSummaryParams, signal?: AbortSignal): Promise<TaskSummary> {
  return dataOf(await api.GET("/tasks/summary", { params: { query: params }, signal })).data;
}

export async function fetchTask(id: string, signal?: AbortSignal): Promise<Task> {
  return dataOf(await api.GET("/tasks/{id}", { params: { path: { id } }, signal })).data;
}

export async function registerTask(body: RegisterTaskBody): Promise<Task> {
  return dataOf(await api.POST("/tasks", { body })).data;
}

export async function updateTask(id: string, body: UpdateTaskBody): Promise<Task> {
  return dataOf(await api.PATCH("/tasks/{id}", { params: { path: { id } }, body })).data;
}

export async function changeTaskStatus(id: string, body: ChangeTaskStatusBody): Promise<Task> {
  return dataOf(await api.POST("/tasks/{id}/status", { params: { path: { id } }, body })).data;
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
