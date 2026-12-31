import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { InspectionRoundPage } from "@/features/tasks/components/inspection-round-page";

export const metadata: Metadata = { title: "Vistoria de hoje" };

export default function InspectionRoundRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <InspectionRoundPage />
      </Suspense>
    </FreshPage>
  );
}
