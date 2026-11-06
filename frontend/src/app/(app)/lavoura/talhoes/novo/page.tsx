import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { FieldFormPage } from "@/features/farming/components/field-form";

export const metadata: Metadata = { title: "Novo talhão" };

export default function FieldCreateRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <FieldFormPage />
      </Suspense>
    </FreshPage>
  );
}
