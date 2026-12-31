import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RoutinesPage } from "@/features/tasks/components/routines-page";

export const metadata: Metadata = { title: "Rotinas" };

export default function RoutinesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={8} mobileRows={5} />}>
        <RoutinesPage />
      </Suspense>
    </FreshPage>
  );
}
