import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RunImportPage } from "@/features/payroll/components/run-import-page";

export const metadata: Metadata = { title: "Importar folha" };

export default function RunImportRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={6} mobileRows={5} />}>
        <RunImportPage />
      </Suspense>
    </FreshPage>
  );
}
