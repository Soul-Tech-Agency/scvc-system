import type { UseQueryResult } from "@tanstack/react-query";

import type { NoticeCategory } from "@/components/shared/notice-categories";
import { isApiError } from "@/lib/api/api-error";
import type { NoticeTone } from "@/lib/notice-tones";

export type AppNotice = {
  id: string;
  category: NoticeCategory;
  isUrgent?: boolean;
  isSoon?: boolean;
  title: string;
  detail: string;
  isLong?: boolean;
  count?: number;
  href: string;
  shortcut?: { label: string; href: string };
  dismiss?: () => Promise<boolean>;
};

export type NoticeSignal = {
  id: string;
  count: number;
  items?: string[];
  tone: NoticeTone;
  readAt: number;
  toastFor?: string;
  toastTitle?: string;
};

export type NoticeSource = {
  notices: AppNotice[];
  signals: NoticeSignal[];
  isLoading: boolean;
  hasFailed: boolean;
  retry: () => void;
};

const TOTALS_PER_INSTANT = 1000;

export function newestAndTotal(newestAt: number, total: number): number {
  return newestAt * TOTALS_PER_INSTANT + Math.min(total, TOTALS_PER_INSTANT - 1);
}

function isAbsent(error: unknown): boolean {
  return isApiError(error) && (error.status === 403 || error.status === 404);
}

export function noticeSource<T>(
  query: UseQueryResult<T>,
  enabled: boolean,
  toNotices: (data: T) => AppNotice[],
  toSignals: (data: T, readAt: number) => NoticeSignal[],
): NoticeSource {
  const { data, error } = query;
  const isMissing = enabled && data === undefined;
  return {
    notices: !enabled || data === undefined ? [] : toNotices(data),
    signals: !enabled || data === undefined ? [] : toSignals(data, query.dataUpdatedAt),
    isLoading: isMissing && query.isFetching,
    hasFailed: isMissing && (query.isPaused || (query.isError && !query.isFetching && !isAbsent(error))),
    retry: () => void query.refetch(),
  };
}
