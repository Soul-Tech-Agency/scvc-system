import type { Metadata } from "next";
import { Suspense } from "react";

import { CategoryReportPage } from "@/features/finance/components/category-report-page";

export const metadata: Metadata = { title: "Resumo por categoria" };

export default function CategoryReportRoute() {
  return (
    <Suspense>
      <CategoryReportPage />
    </Suspense>
  );
}
