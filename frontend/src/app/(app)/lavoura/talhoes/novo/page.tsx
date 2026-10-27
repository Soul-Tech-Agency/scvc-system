import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { FieldFormPage } from "@/features/farming/components/field-form";

export const metadata: Metadata = { title: "Novo talhão" };

export default function FieldCreateRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <FieldFormPage />
    </Suspense>
  );
}
