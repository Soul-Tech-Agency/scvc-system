import type { Metadata } from "next";
import { Suspense } from "react";

import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { HarvestClosingFormPage } from "@/features/finance/components/harvest-closing-form-page";

export const metadata: Metadata = { title: "Fechar safra" };

export default function NewHarvestClosingRoute() {
  return (
    <GrainMerchantOnly>
      <Suspense>
        <HarvestClosingFormPage />
      </Suspense>
    </GrainMerchantOnly>
  );
}
