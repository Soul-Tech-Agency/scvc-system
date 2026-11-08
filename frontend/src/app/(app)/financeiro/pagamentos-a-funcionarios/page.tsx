import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { EmployeePaymentsPage } from "@/features/finance/components/employee-payments-page";

export const metadata: Metadata = { title: "Pagamentos a funcionários" };

export default function EmployeePaymentsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <EmployeePaymentsPage />
      </Suspense>
    </FreshPage>
  );
}
