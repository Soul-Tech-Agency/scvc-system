import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { RemovedCompaniesPage } from "@/features/party/components/removed-companies-page";

export const metadata: Metadata = { title: "Companhias removidas" };

export default function RemovedCompaniesRoute() {
  return (
    <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
      <RemovedCompaniesPage />
    </Suspense>
  );
}
