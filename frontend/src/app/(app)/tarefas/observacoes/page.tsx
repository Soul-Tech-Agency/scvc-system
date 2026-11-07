import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ObservationsPage } from "@/features/tasks/components/observations-page";

export const metadata: Metadata = { title: "Observações" };

export default function ObservationsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={8} mobileRows={5} />}>
        <ObservationsPage />
      </Suspense>
    </FreshPage>
  );
}
