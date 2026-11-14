import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RunEntryPage } from "@/features/payroll/components/run-entry-page";

export const metadata: Metadata = { title: "Registrar folha" };

export default function RunEntryRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={8} mobileRows={6} />}>
        <RunEntryPage />
      </Suspense>
    </FreshPage>
  );
}
