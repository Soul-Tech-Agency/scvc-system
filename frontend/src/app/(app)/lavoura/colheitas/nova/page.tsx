import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { HarvestRecordCreatePage } from "@/features/farming/components/harvest-record-form";

export const metadata: Metadata = { title: "Registrar colheita" };

export default function HarvestRecordCreateRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <HarvestRecordCreatePage />
    </Suspense>
  );
}
