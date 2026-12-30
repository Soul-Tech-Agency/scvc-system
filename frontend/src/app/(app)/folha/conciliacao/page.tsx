import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ReconciliationPage } from "@/features/payroll/components/reconciliation-page";

export const metadata: Metadata = { title: "Conciliação" };

export default function ReconciliationRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <ReconciliationPage />
      </Suspense>
    </FreshPage>
  );
}
