import { useInfiniteQuery, useMutation, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import { useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import { taskKeys } from "./keys";
import { responsibleSchema, type Responsible } from "./people";
import { sendOnce, type RetryKey } from "./send-once";

type TimelineEntryData = components["schemas"]["TimelineEntryData"];

const COMMENTS_PATH = "/tasks/{id}/comments";

export type TimelineEntry = Omit<TimelineEntryData, "author"> & { author: Responsible | null };
export type CommentChange = { text: string; correcting?: { id: string; seenText: string } };

function toEntry(entry: TimelineEntryData): TimelineEntry {
  return { ...entry, author: entry.author ? responsibleSchema.parse(entry.author) : null };
}

async function fetchTimeline(taskId: string, after: string | null, signal: AbortSignal) {
  const query = after ? { after } : {};
  const { data, next_cursor } = dataOf(
    await api.GET("/tasks/{id}/timeline", { params: { path: { id: taskId }, query }, signal }),
  );
  return { entries: data.map(toEntry), next_cursor };
}

async function saveComment(taskId: string, { text, correcting }: CommentChange, key: RetryKey): Promise<void> {
  if (correcting) {
    const params = { path: { id: taskId, comment_id: correcting.id } };
    dataOf(
      await api.PATCH("/tasks/{id}/comments/{comment_id}", { params, body: { text, seen_text: correcting.seenText } }),
    );
    return;
  }
  await sendOnce(key, async (header) =>
    dataOf(await api.POST(COMMENTS_PATH, { params: { path: { id: taskId }, header }, body: { text } })),
  );
}

export function useTaskTimeline(taskId: string) {
  return useInfiniteQuery({
    queryKey: taskKeys.timeline(taskId),
    queryFn: ({ pageParam, signal }) => fetchTimeline(taskId, pageParam, signal),
    initialPageParam: null as string | null,
    getNextPageParam: (last) => last.next_cursor,
  });
}

export function useSaveComment(taskId: string) {
  const queryClient = useQueryClient();
  const key = useRegisterKey(COMMENTS_PATH, taskId);
  return useMutation({
    mutationFn: (change: CommentChange) => saveComment(taskId, change, key),
    onSettled: () => queryClient.invalidateQueries({ queryKey: taskKeys.timeline(taskId) }),
  });
}
