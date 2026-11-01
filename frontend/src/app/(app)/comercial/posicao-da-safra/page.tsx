import type { Metadata } from "next";
import { Suspense } from "react";

import { HarvestPositionEntry } from "@/features/finance/components/harvest-position-entry";

export const metadata: Metadata = { title: "Posição da safra" };

export default function HarvestPositionRoute() {
  return (
    <Suspense>
      <HarvestPositionEntry />
    </Suspense>
  );
}
