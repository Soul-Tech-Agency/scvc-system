import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ShiftsPage } from "@/features/drying/components/shifts-page";

export const metadata: Metadata = { title: "Turnos de secagem" };

export default function ShiftsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={8} mobileRows={5} />}>
        <ShiftsPage />
      </Suspense>
    </FreshPage>
  );
}
