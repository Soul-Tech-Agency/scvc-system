import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { QualityStandardNewPage } from "@/features/finance/components/quality-standard-form";

export const metadata: Metadata = { title: "Novo padrão" };

export default function QualityStandardNewRoute() {
  return (
    <FreshPage>
      <Suspense>
        <QualityStandardNewPage />
      </Suspense>
    </FreshPage>
  );
}
