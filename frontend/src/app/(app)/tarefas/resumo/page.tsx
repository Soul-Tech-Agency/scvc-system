import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { MonthSummaryPage } from "@/features/tasks/components/month-summary-page";

export const metadata: Metadata = { title: "Resumo do mês" };

export default function MonthSummaryRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
        <MonthSummaryPage />
      </Suspense>
    </FreshPage>
  );
}
