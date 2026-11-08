import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { ExpenseReportPage } from "@/features/finance/components/expense-report-page";

export const metadata: Metadata = { title: "Relatório de gastos" };

export default function ExpenseReportRoute() {
  return (
    <FreshPage>
      <Suspense>
        <ExpenseReportPage />
      </Suspense>
    </FreshPage>
  );
}
