import type { Metadata } from "next";
import { Suspense } from "react";

import { EmployeePaymentsSummaryPage } from "@/features/finance/components/employee-payments-summary-page";

export const metadata: Metadata = { title: "Resumo dos pagamentos a funcionários" };

export default function EmployeePaymentsSummaryRoute() {
  return (
    <Suspense>
      <EmployeePaymentsSummaryPage />
    </Suspense>
  );
}
