import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RemovedCompaniesPage } from "@/features/party/components/removed-companies-page";

export const metadata: Metadata = { title: "Companhias removidas" };

export default function RemovedCompaniesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
        <RemovedCompaniesPage />
      </Suspense>
    </FreshPage>
  );
}
