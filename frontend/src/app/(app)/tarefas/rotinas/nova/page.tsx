import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RoutineCreatePage } from "@/features/tasks/components/routine-form";

export const metadata: Metadata = { title: "Nova rotina" };

export default function NewRoutineRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
        <RoutineCreatePage />
      </Suspense>
    </FreshPage>
  );
}
