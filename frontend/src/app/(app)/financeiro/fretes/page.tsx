import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { FreightsPage } from "@/features/finance/components/freights-page";

export const metadata: Metadata = { title: "Fretes" };

export default function FreightsRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <FreightsPage />
    </Suspense>
  );
}
