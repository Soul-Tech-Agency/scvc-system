import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { SilosPage } from "@/features/drying/components/silos-page";

export const metadata: Metadata = { title: "Silos" };

export default function SilosRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
        <SilosPage />
      </Suspense>
    </FreshPage>
  );
}
