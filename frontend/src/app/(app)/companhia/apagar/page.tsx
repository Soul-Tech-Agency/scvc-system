import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { ActiveCompanyPurgePage } from "@/features/party/components/company-purge-page";

export const metadata: Metadata = { title: "Apagar a companhia" };

export default function CompanyPurgeRoute() {
  return (
    <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
      <ActiveCompanyPurgePage />
    </Suspense>
  );
}
