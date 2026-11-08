import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { HarvestPositionEntry } from "@/features/finance/components/harvest-position-entry";

export const metadata: Metadata = { title: "Posição da safra" };

export default function HarvestPositionRoute() {
  return (
    <FreshPage>
      <Suspense>
        <HarvestPositionEntry />
      </Suspense>
    </FreshPage>
  );
}
