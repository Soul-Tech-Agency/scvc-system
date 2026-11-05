import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { MovementFormPage } from "@/features/inventory/components/movement-form";

export const metadata: Metadata = { title: "Registrar movimento" };

export default function MovementFormRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
        <MovementFormPage />
      </Suspense>
    </FreshPage>
  );
}
