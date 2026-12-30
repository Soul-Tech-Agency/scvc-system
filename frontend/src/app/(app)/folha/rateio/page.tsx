import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { AllocationsPage } from "@/features/payroll/components/allocations-page";

export const metadata: Metadata = { title: "Rateio" };

export default function AllocationsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={6} mobileRows={5} />}>
        <AllocationsPage />
      </Suspense>
    </FreshPage>
  );
}
