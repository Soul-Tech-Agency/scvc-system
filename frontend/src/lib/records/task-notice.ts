import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { formatCount } from "@/lib/formatters";
import { isUnauthenticated } from "@/lib/query-client";

export type TaskNotice = components["schemas"]["TaskNoticeData"];

export const TASK_NOTICE_KEY = ["tasks", "notice"] as const;
const NOTICE_REFRESH_MS = 60_000;

async function fetchTaskNotice(signal?: AbortSignal): Promise<TaskNotice> {
  return dataOf(await api.GET("/tasks/mine/notice", { signal })).data;
}

export function useTaskNoticeQuery(enabled = true, inHiddenTab = false) {
  return useQuery({
    queryKey: TASK_NOTICE_KEY,
    queryFn: ({ signal }) => fetchTaskNotice(signal),
    refetchInterval: (query) => (isUnauthenticated(query.state.error) ? false : NOTICE_REFRESH_MS),
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}

export function needYouText(count: number): string {
  return `${formatCount(count)} ${count === 1 ? "precisa" : "precisam"} de você`;
}

export function taskNoticeLines(notice: TaskNotice | undefined): { id: string; text: string }[] {
  if (!notice) return [];
  return [
    { id: "due_today", count: notice.due_today, one: "tarefa sua vence hoje", many: "tarefas suas vencem hoje" },
    { id: "overdue", count: notice.overdue, one: "tarefa sua está atrasada", many: "tarefas suas estão atrasadas" },
  ]
    .filter(({ count }) => count > 0)
    .map(({ id, count, one, many }) => ({ id, text: `${formatCount(count)} ${count === 1 ? one : many}` }));
}
