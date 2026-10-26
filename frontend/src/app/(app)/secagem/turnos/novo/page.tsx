import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { ShiftFormPage } from "@/features/drying/components/shift-form";

export const metadata: Metadata = { title: "Abrir turno" };

export default function ShiftCreateRoute() {
  return (
    <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
      <ShiftFormPage />
    </Suspense>
  );
}
