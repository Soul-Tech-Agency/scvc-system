import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { PartnerTaxProfilesPage } from "@/features/fiscal/components/partner-tax-profiles-page";

export const metadata: Metadata = { title: "Perfil fiscal dos parceiros" };

export default function PartnerTaxProfilesRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <PartnerTaxProfilesPage />
    </Suspense>
  );
}
