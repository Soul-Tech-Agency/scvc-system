import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { LoadingState } from "@/components/shared/loading-state";
import { WithdrawalsPage } from "@/features/finance/components/withdrawals-page";

export const metadata: Metadata = { title: "Retiradas" };

export default function WithdrawalsRoute() {
  return (
    <FreshPage>
      <GrainMerchantOnly>
        <Suspense fallback={<LoadingState />}>
          <WithdrawalsPage />
        </Suspense>
      </GrainMerchantOnly>
    </FreshPage>
  );
}
