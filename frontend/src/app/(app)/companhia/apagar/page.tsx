import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ActiveCompanyPurgePage } from "@/features/party/components/company-purge-page";

export const metadata: Metadata = { title: "Apagar a companhia" };

export default function CompanyPurgeRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
        <ActiveCompanyPurgePage />
      </Suspense>
    </FreshPage>
  );
}
