import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { SectorCostsPage } from "@/features/payroll/components/sector-costs-page";

export const metadata: Metadata = { title: "Custo por setor" };

export default function SectorCostsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={5} mobileRows={5} />}>
        <SectorCostsPage />
      </Suspense>
    </FreshPage>
  );
}
