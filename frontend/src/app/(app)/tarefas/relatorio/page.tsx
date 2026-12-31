import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { DailyReportPage } from "@/features/tasks/components/daily-report-page";

export const metadata: Metadata = { title: "Relatório do dia" };

export default function DailyReportRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={6} mobileRows={6} />}>
        <DailyReportPage />
      </Suspense>
    </FreshPage>
  );
}
