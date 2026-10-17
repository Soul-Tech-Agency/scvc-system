import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { WithholdingTaxesPage } from "@/features/finance/components/withholding-taxes-page";

export const metadata: Metadata = { title: "Impostos cadastrados" };

export default function WithholdingTaxesRoute() {
  return (
    <Suspense fallback={<LoadingState rows={3} mobileRows={3} />}>
      <WithholdingTaxesPage />
    </Suspense>
  );
}
