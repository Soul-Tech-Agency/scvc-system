import type { Metadata } from "next";
import { Suspense } from "react";

import { HarvestPositionPage } from "@/features/finance/components/harvest-position-page";

export const metadata: Metadata = { title: "Posição da safra" };

export default function HarvestPositionRoute() {
  return (
    <Suspense>
      <HarvestPositionPage />
    </Suspense>
  );
}
