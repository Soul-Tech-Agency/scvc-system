import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ApplicationsPage } from "@/features/farming/components/applications-page";

export const metadata: Metadata = { title: "Aplicações" };

export default function ApplicationsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ApplicationsPage />
      </Suspense>
    </FreshPage>
  );
}
