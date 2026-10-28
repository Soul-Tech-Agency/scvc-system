import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { HarvestComparisonPage } from "@/features/farming/components/harvest-comparison-page";

export const metadata: Metadata = { title: "Comparação da safra" };

export default function HarvestComparisonRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <HarvestComparisonPage />
    </Suspense>
  );
}
