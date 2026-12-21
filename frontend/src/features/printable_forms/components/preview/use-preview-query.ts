"use client";

import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import { isApiError, isNetworkError } from "@/lib/api/api-error";

import { formsKeys } from "../../api/keys";
import type { PathMessage } from "../../api/types";
import { TEXTS } from "../../lib/texts";
import type { PreviewNotice, PreviewStatus } from "@/components/shared/pages-preview";

export const BUSY_RETRY_MS = 3_000;
export const TOO_MANY_WAIT_MS = 30_000;

export function detailsOf(error: unknown): PathMessage[] {
  if (!isApiError(error)) return [];
  const details = error.details.details;
  if (!Array.isArray(details)) return [];
  return details.filter(
    (item): item is PathMessage =>
      typeof item === "object" && item !== null && typeof (item as PathMessage).path === "string" && typeof (item as PathMessage).message === "string",
  );
}

export function noticeFor(error: unknown): PreviewNotice {
  if (!error) return null;
  if (isNetworkError(error)) return { text: TEXTS.notice.network, role: "alert" };
  if (!isApiError(error)) return { text: TEXTS.notice.network, role: "alert" };
  if (error.status === 422 && error.code === "invalid") return { text: TEXTS.notice.invalid, role: "alert" };
  if (error.status === 429) return { text: error.message || TEXTS.notice.tooMany, role: "status" };
  if (error.code === "render_busy" || error.status === 503) return { text: error.message || TEXTS.notice.busy, role: "status" };
  if (error.status === 413) return { text: error.message || TEXTS.notice.tooLarge, role: "alert" };
  return { text: error.message, role: "alert" };
}

export function isBusy(error: unknown): boolean {
  return isApiError(error) && (error.code === "render_busy" || error.status === 503);
}

export function usePreviewQuery<TInput, TResult>({
  scope,
  input,
  latest,
  fetcher,
  enabled = true,
}: {
  scope: string;
  input: TInput | null;
  latest: TInput | null;
  fetcher: (input: TInput, signal: AbortSignal) => Promise<TResult>;
  enabled?: boolean;
}) {
  const key = input === null ? null : JSON.stringify(input);
  const [blocked, setBlocked] = useState<PreviewNotice>(null);
  const [seenError, setSeenError] = useState<unknown>(null);

  useEffect(() => {
    if (!blocked) return;
    const timer = setTimeout(() => setBlocked(null), TOO_MANY_WAIT_MS);
    return () => clearTimeout(timer);
  }, [blocked]);

  const query = useQuery({
    queryKey: [...formsKeys.all, "preview", scope, key],
    queryFn: ({ signal }) => fetcher(input as TInput, signal),
    enabled: enabled && input !== null && blocked === null,
    placeholderData: keepPreviousData,
    staleTime: Infinity,
    gcTime: 60_000,
    refetchOnWindowFocus: false,
    retry: (count, error) => isBusy(error) && count < 1,
    retryDelay: BUSY_RETRY_MS,
  });
  if (query.error && query.error !== seenError) {
    setSeenError(query.error);
    if (isApiError(query.error) && query.error.status === 429) setBlocked(noticeFor(query.error));
  }
  const [lastGood, setLastGood] = useState<TResult | undefined>(undefined);
  if (query.data !== undefined && query.data !== lastGood && !query.isPlaceholderData) setLastGood(query.data);
  const stale = latest !== null && JSON.stringify(latest) !== key;
  let status: PreviewStatus;
  if (query.isError) status = "error";
  else if (query.isPending) status = "loading";
  else if (query.isFetching) status = query.data ? "updating" : "loading";
  else if (stale) status = "stale";
  else status = "ready";
  return {
    data: query.data ?? lastGood,
    error: query.error,
    status,
    notice: query.isError ? noticeFor(query.error) : blocked,
    refresh: () => void query.refetch(),
  };
}
