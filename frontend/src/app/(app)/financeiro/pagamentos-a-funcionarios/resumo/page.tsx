import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { EmployeePaymentsSummaryPage } from "@/features/finance/components/employee-payments-summary-page";

export const metadata: Metadata = { title: "Resumo dos pagamentos a funcionários" };

export default function EmployeePaymentsSummaryRoute() {
  return (
    <FreshPage>
      <Suspense>
        <EmployeePaymentsSummaryPage />
      </Suspense>
    </FreshPage>
  );
}
