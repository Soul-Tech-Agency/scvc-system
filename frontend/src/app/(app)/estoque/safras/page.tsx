import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { HarvestsPage } from "@/features/inventory/components/harvests-page";

export const metadata: Metadata = { title: "Safras" };

export default function HarvestsRoute() {
  return (
    <Suspense fallback={<LoadingState rows={6} />}>
      <HarvestsPage />
    </Suspense>
  );
}
