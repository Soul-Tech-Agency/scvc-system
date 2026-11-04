import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { PurchaseFormPage } from "@/features/finance/components/purchase-form";

export const metadata: Metadata = { title: "Registrar compra" };

export default function PurchaseCreateRoute() {
  return (
    <FreshPage>
      <GrainMerchantOnly>
        <Suspense>
          <PurchaseFormPage />
        </Suspense>
      </GrainMerchantOnly>
    </FreshPage>
  );
}
