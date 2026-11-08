import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ApplicationFormPage } from "@/features/farming/components/application-form";

export const metadata: Metadata = { title: "Registrar aplicação" };

export default function ApplicationCreateRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ApplicationFormPage />
      </Suspense>
    </FreshPage>
  );
}
