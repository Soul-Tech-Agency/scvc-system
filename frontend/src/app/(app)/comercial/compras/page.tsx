import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { LoadingState } from "@/components/shared/loading-state";
import { PurchasesPage } from "@/features/finance/components/purchases-page";

export const metadata: Metadata = { title: "Compras de grão" };

export default function PurchasesRoute() {
  return (
    <FreshPage>
      <GrainMerchantOnly>
        <Suspense fallback={<LoadingState />}>
          <PurchasesPage />
        </Suspense>
      </GrainMerchantOnly>
    </FreshPage>
  );
}
