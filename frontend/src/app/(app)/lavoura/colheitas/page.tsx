import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { HarvestRecordsPage } from "@/features/farming/components/harvest-records-page";

export const metadata: Metadata = { title: "Colheitas" };

export default function HarvestRecordsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <HarvestRecordsPage />
      </Suspense>
    </FreshPage>
  );
}
