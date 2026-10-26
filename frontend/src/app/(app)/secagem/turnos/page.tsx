import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { ShiftsPage } from "@/features/drying/components/shifts-page";

export const metadata: Metadata = { title: "Turnos de secagem" };

export default function ShiftsRoute() {
  return (
    <Suspense fallback={<LoadingState rows={8} mobileRows={5} />}>
      <ShiftsPage />
    </Suspense>
  );
}
