import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { LoadingState } from "@/components/shared/loading-state";
import { WithholdingsPage } from "@/features/finance/components/withholdings-page";

export const metadata: Metadata = { title: "Impostos retidos" };

export default function WithholdingsRoute() {
  return (
    <FreshPage>
      <GrainMerchantOnly>
        <Suspense fallback={<LoadingState rows={8} mobileRows={5} />}>
          <WithholdingsPage />
        </Suspense>
      </GrainMerchantOnly>
    </FreshPage>
  );
}
