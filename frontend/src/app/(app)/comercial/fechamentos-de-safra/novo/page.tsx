import type { Metadata } from "next";
import { Suspense } from "react";

import { HarvestClosingFormPage } from "@/features/finance/components/harvest-closing-form-page";

export const metadata: Metadata = { title: "Fechar safra" };

export default function NewHarvestClosingRoute() {
  return (
    <Suspense>
      <HarvestClosingFormPage />
    </Suspense>
  );
}
