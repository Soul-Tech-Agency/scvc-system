import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { MonthsPage } from "@/features/finance/period-close/components/months-page";

export const metadata: Metadata = { title: "Fechamento" };

export default function PeriodCloseRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={6} mobileRows={4} />}>
        <MonthsPage />
      </Suspense>
    </FreshPage>
  );
}
