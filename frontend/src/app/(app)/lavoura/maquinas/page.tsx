import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { MachinesPage } from "@/features/farming/components/machines-page";

export const metadata: Metadata = { title: "Máquinas" };

export default function MachinesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <MachinesPage />
      </Suspense>
    </FreshPage>
  );
}
