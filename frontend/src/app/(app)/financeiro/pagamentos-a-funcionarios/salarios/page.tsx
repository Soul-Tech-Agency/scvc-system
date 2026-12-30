import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { MonthSalariesPage } from "@/features/finance/components/month-salaries-page";

export const metadata: Metadata = { title: "Salários do mês" };

export default function MonthSalariesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <MonthSalariesPage />
      </Suspense>
    </FreshPage>
  );
}
