import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { HarvestRecordCreatePage } from "@/features/farming/components/harvest-record-form";

export const metadata: Metadata = { title: "Registrar colheita" };

export default function HarvestRecordCreateRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <HarvestRecordCreatePage />
      </Suspense>
    </FreshPage>
  );
}
