import { queryOptions, useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { WEIGHING_KINDS, type CompanyKind } from "@/lib/navigation";
import { hasPermission, type Membership } from "@/lib/permissions";

export type ScaleReviewSummary = components["schemas"]["ScaleReviewSummaryData"];

export const SCALE_REVIEW_HREF = "/balanca/revisao";
export const SCALE_REVIEW_SUMMARY_KEY = ["weighing", "scale-reviews", "summary"] as const;
export const SUMMARY_REFRESH_MS = 60_000;

export async function fetchScaleReviewSummary(signal?: AbortSignal): Promise<ScaleReviewSummary> {
  return dataOf(await api.GET("/scale-reviews/summary", { signal })).data;
}

export function scaleReviewSummaryQueryOptions() {
  return queryOptions({
    queryKey: SCALE_REVIEW_SUMMARY_KEY,
    queryFn: ({ signal }) => fetchScaleReviewSummary(signal),
  });
}

export function useScaleReviewSummaryQuery(enabled = true) {
  return useQuery({
    ...scaleReviewSummaryQueryOptions(),
    refetchInterval: SUMMARY_REFRESH_MS,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  });
}

function isWeighingCompany(kind: CompanyKind): boolean {
  return WEIGHING_KINDS.includes(kind);
}

export function canSeeScaleReviewBanners(kind: CompanyKind, membership: Membership | null | undefined): boolean {
  return isWeighingCompany(kind) && hasPermission(membership, "ticket:update");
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
