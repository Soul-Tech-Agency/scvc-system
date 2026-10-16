import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { TaxProfilesPage } from "@/features/fiscal/components/tax-profiles-page";

export const metadata: Metadata = { title: "Perfis fiscais de cliente" };

export default function TaxProfilesRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <TaxProfilesPage />
    </Suspense>
  );
}
