import type { Metadata } from "next";
import { Suspense } from "react";

import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { PurchaseFormPage } from "@/features/finance/components/purchase-form";

export const metadata: Metadata = { title: "Registrar compra" };

export default function PurchaseCreateRoute() {
  return (
    <GrainMerchantOnly>
      <Suspense>
        <PurchaseFormPage />
      </Suspense>
    </GrainMerchantOnly>
  );
}
