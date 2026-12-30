import { focusManager, queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { WEIGHING_KINDS, type CompanyKind } from "@/lib/navigation";
import { hasPermission, type Membership } from "@/lib/permissions";
import { isUnauthenticated } from "@/lib/query-client";

export type ScaleReviewSummary = components["schemas"]["ScaleReviewSummaryData"];

export const SCALE_REVIEW_HREF = "/balanca/revisao";
export const SCALE_REVIEW_SUMMARY_KEY = ["weighing", "scale-reviews", "summary"] as const;
export const SUMMARY_REFRESH_MS = 30_000;
const HIDDEN_REFRESH_MS = 60_000;

const NEWER_COUNTS: Pick<ScaleReviewSummary, "months_closed" | "awaiting_links" | "rejected" | "possible_duplicates"> = {
  months_closed: 0,
  awaiting_links: 0,
  rejected: 0,
  possible_duplicates: 0,
};

export async function fetchScaleReviewSummary(signal?: AbortSignal): Promise<ScaleReviewSummary> {
  return { ...NEWER_COUNTS, ...dataOf(await api.GET("/scale-reviews/summary", { signal })).data };
}

export function scaleReviewSummaryQueryOptions() {
  return queryOptions({
    queryKey: SCALE_REVIEW_SUMMARY_KEY,
    queryFn: ({ signal }) => fetchScaleReviewSummary(signal),
  });
}

export function scaleRefreshing(enabled: boolean, inHiddenTab: boolean) {
  return {
    refetchInterval: (query: { state: { error: Error | null } }) => {
      if (isUnauthenticated(query.state.error)) return false as const;
      return focusManager.isFocused() ? SUMMARY_REFRESH_MS : HIDDEN_REFRESH_MS;
    },
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  };
}

export function useScaleReviewSummaryQuery(enabled = true, inHiddenTab = false) {
  return useQuery({ ...scaleReviewSummaryQueryOptions(), ...scaleRefreshing(enabled, inHiddenTab) });
}

function isWeighingCompany(kind: CompanyKind): boolean {
  return WEIGHING_KINDS.includes(kind);
}

export function canSeeScaleReviewCounter(kind: CompanyKind, membership: Membership | null | undefined): boolean {
  return isWeighingCompany(kind) && hasPermission(membership, "ticket:read");
}

type ReviewCounts = Pick<ScaleReviewSummary, "removals" | "changes"> & Partial<Pick<ScaleReviewSummary, "months_closed">>;

export function scaleReviewCount(summary: ReviewCounts | undefined): number {
  if (!summary) return 0;
  return summary.removals + summary.changes + (summary.months_closed ?? 0);
}

export function scaleReviewCountLabel(count: number): string {
  return count > 99 ? "99+" : String(count);
}
