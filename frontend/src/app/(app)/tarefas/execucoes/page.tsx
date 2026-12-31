import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RoutineRunsPage } from "@/features/tasks/components/routine-runs-page";

export const metadata: Metadata = { title: "Execuções" };

export default function RoutineRunsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={8} mobileRows={5} />}>
        <RoutineRunsPage />
      </Suspense>
    </FreshPage>
  );
}
