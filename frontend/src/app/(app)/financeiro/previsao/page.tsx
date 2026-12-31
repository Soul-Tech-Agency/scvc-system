import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { CashForecastPage } from "@/features/finance/components/cash-forecast-page";

export const metadata: Metadata = { title: "Previsão do caixa" };

export default function CashForecastRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={6} mobileRows={4} />}>
        <CashForecastPage />
      </Suspense>
    </FreshPage>
  );
}
