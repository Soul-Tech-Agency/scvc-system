import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { TaxRulesPage } from "@/features/fiscal/components/tax-rules-page";

export const metadata: Metadata = { title: "Regras fiscais" };

export default function TaxRulesRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <TaxRulesPage />
    </Suspense>
  );
}
