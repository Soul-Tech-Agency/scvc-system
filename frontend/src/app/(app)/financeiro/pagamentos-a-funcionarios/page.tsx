import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { EmployeePaymentsPage } from "@/features/finance/components/employee-payments-page";

export const metadata: Metadata = { title: "Pagamentos a funcionários" };

export default function EmployeePaymentsRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <EmployeePaymentsPage />
    </Suspense>
  );
}
