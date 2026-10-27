import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { ApplicationsPage } from "@/features/farming/components/applications-page";

export const metadata: Metadata = { title: "Aplicações" };

export default function ApplicationsRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <ApplicationsPage />
    </Suspense>
  );
}
