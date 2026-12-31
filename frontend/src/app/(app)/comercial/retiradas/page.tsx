import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { WithdrawalsPage } from "@/features/finance/components/withdrawals-page";

export const metadata: Metadata = { title: "Retiradas" };

export default function WithdrawalsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <WithdrawalsPage />
      </Suspense>
    </FreshPage>
  );
}
