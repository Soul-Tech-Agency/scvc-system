import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { NewObservationPage } from "@/features/tasks/components/observation-form";

export const metadata: Metadata = { title: "Nova observação" };

export default function NewObservationRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <NewObservationPage />
      </Suspense>
    </FreshPage>
  );
}
