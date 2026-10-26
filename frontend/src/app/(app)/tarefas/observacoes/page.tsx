import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { ObservationsPage } from "@/features/tasks/components/observations-page";

export const metadata: Metadata = { title: "Observações" };

export default function ObservationsRoute() {
  return (
    <Suspense fallback={<LoadingState rows={8} mobileRows={5} />}>
      <ObservationsPage />
    </Suspense>
  );
}
