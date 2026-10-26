import type { Metadata } from "next";
import { Suspense } from "react";

import { QualityStandardNewPage } from "@/features/finance/components/quality-standard-form";

export const metadata: Metadata = { title: "Novo padrão" };

export default function QualityStandardNewRoute() {
  return (
    <Suspense>
      <QualityStandardNewPage />
    </Suspense>
  );
}
