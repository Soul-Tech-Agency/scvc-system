import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { HarvestsPage } from "@/features/inventory/components/harvests-page";

export const metadata: Metadata = { title: "Safras" };

export default function HarvestsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={6} />}>
        <HarvestsPage />
      </Suspense>
    </FreshPage>
  );
}
