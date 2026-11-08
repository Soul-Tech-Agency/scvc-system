import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { HarvestComparisonPage } from "@/features/farming/components/harvest-comparison-page";

export const metadata: Metadata = { title: "Comparação da safra" };

export default function HarvestComparisonRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <HarvestComparisonPage />
      </Suspense>
    </FreshPage>
  );
}
