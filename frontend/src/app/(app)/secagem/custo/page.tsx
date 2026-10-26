import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { CostPage } from "@/features/drying/components/cost-page";

export const metadata: Metadata = { title: "Custo da secagem e limpeza" };

export default function DryingCostRoute() {
  return (
    <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
      <CostPage />
    </Suspense>
  );
}
