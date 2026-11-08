import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { PropertiesPage } from "@/features/farming/components/properties-page";

export const metadata: Metadata = { title: "Propriedades" };

export default function PropertiesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <PropertiesPage />
      </Suspense>
    </FreshPage>
  );
}
