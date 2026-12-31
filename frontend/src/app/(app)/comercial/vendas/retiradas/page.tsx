import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { CompanyWithdrawalsPage } from "@/features/finance/components/company-withdrawals-page";

export const metadata: Metadata = { title: "Retiradas da companhia" };

export default function CompanyWithdrawalsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <CompanyWithdrawalsPage />
      </Suspense>
    </FreshPage>
  );
}
