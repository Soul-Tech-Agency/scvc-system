import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { FreightsPage } from "@/features/finance/components/freights-page";

export const metadata: Metadata = { title: "Fretes" };

export default function FreightsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <FreightsPage />
      </Suspense>
    </FreshPage>
  );
}
