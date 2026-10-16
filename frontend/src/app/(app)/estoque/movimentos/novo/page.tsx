import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { MovementFormPage } from "@/features/inventory/components/movement-form";

export const metadata: Metadata = { title: "Registrar movimento" };

export default function MovementFormRoute() {
  return (
    <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
      <MovementFormPage />
    </Suspense>
  );
}
