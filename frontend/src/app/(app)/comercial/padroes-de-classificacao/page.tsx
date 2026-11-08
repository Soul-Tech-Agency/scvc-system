import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { QualityStandardsPage } from "@/features/finance/components/quality-standards-page";

export const metadata: Metadata = { title: "Padrões de classificação" };

export default function QualityStandardsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <QualityStandardsPage />
      </Suspense>
    </FreshPage>
  );
}
