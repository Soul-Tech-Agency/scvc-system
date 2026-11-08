import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { ExpenseReportPrintPage } from "@/features/finance/components/expense-report-print-page";

export const metadata: Metadata = { title: "Relatório de gastos para impressão" };

export default function ExpenseReportPrintRoute() {
  return (
    <FreshPage>
      <Suspense>
        <ExpenseReportPrintPage />
      </Suspense>
    </FreshPage>
  );
}
