import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { NewObservationPage } from "@/features/tasks/components/observation-form";

export const metadata: Metadata = { title: "Nova observação" };

export default function NewObservationRoute() {
  return (
    <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
      <NewObservationPage />
    </Suspense>
  );
}
