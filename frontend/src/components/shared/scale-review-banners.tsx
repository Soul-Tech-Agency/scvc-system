"use client";

import { Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";

import { BANNER_ACTION_CLASSES, ShellBanner } from "@/components/shared/shell-banner";
import { Button } from "@/components/ui/button";
import type { CompanyKind } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";
import {
  SCALE_REVIEW_HREF,
  canSeeScaleReviewBanners,
  useScaleReviewSummaryQuery,
} from "@/lib/records/scale-review-summary";

export function removalsSentence(count: number): string {
  return count === 1
    ? "Há 1 exclusão da balança para revisar."
    : `Há ${count} exclusões da balança para revisar.`;
}

export function changesSentence(count: number): string {
  return count === 1
    ? "Há 1 alteração da balança para revisar."
    : `Há ${count} alterações da balança para revisar.`;
}

export function reasonsSentence(count: number): string {
  return count === 1
    ? "Há 1 ticket excluído na balança sem motivo."
    : `Há ${count} tickets excluídos na balança sem motivo.`;
}

export function ScaleReviewBanners({ kind, membership }: { kind: CompanyKind; membership: Membership }) {
  const pathname = usePathname();
  const allowed = canSeeScaleReviewBanners(kind, membership);
  const summary = useScaleReviewSummaryQuery(allowed);
  const data = summary.data;

  if (!allowed || !data?.can_decide || pathname === SCALE_REVIEW_HREF) return null;

  const showReview = data.removals > 0 || data.changes > 0;
  const showReasons = data.reasons_pending > 0;
  if (!showReview && !showReasons) return null;

  const reviewTab = data.removals > 0 ? "exclusoes" : "alteracoes";

  return (
    <div role="group" aria-label="Avisos da balança" className="flex flex-col gap-2">
      {showReview ? (
        <ShellBanner
          variant="warning"
          icon={TriangleAlert}
          live={false}
          action={
            <Button asChild variant="outline" size="sm" className={BANNER_ACTION_CLASSES}>
              <Link href={`${SCALE_REVIEW_HREF}?aba=${reviewTab}`}>Revisar</Link>
            </Button>
          }
        >
          {data.removals > 0 ? <span className="block">{removalsSentence(data.removals)}</span> : null}
          {data.changes > 0 ? <span className="block">{changesSentence(data.changes)}</span> : null}
        </ShellBanner>
      ) : null}
      {showReasons ? (
        <ShellBanner
          variant="info"
          icon={Info}
          live={false}
          action={
            <Button asChild variant="outline" size="sm" className={BANNER_ACTION_CLASSES}>
              <Link href={`${SCALE_REVIEW_HREF}?aba=exclusoes&mostrar=sem-motivo`}>Informar motivo</Link>
            </Button>
          }
        >
          {reasonsSentence(data.reasons_pending)}
        </ShellBanner>
      ) : null}
    </div>
  );
}
