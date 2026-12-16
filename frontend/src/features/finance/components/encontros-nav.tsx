"use client";

import { SectionNav } from "@/components/shared/section-nav";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";

import { useEncontroReviews } from "../api/encontros";
import { ENCONTROS_TEXTS } from "../lib/encontro-texts";
import { FINANCE_PATHS } from "../lib/paths";

export function useCanReadEncontros(): boolean {
  const isOwner = useIsOwner();
  const canReadSettlements = useCan("settlement:read");
  const canReadTitles = useCan("title:read");
  return isOwner || (canReadSettlements && canReadTitles);
}

export function usePendingReviewCount({ enabled = true }: { enabled?: boolean } = {}): number | null {
  const reviews = useEncontroReviews("pending", { enabled });
  return reviews.data ? reviews.data.length : null;
}

export function EncontrosNav({ pendingCount }: { pendingCount: number | null }) {
  const reviewsLabel =
    pendingCount === null ? ENCONTROS_TEXTS.tabReviews : ENCONTROS_TEXTS.tabReviewsCount(pendingCount);
  return (
    <SectionNav
      label={ENCONTROS_TEXTS.nav}
      links={[
        { href: FINANCE_PATHS.encontros, label: ENCONTROS_TEXTS.tabEncontros },
        { href: FINANCE_PATHS.encontroReviews, label: reviewsLabel },
      ]}
    />
  );
}
