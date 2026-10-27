import type { Metadata } from "next";
import { Suspense } from "react";

import { LoadingState } from "@/components/shared/loading-state";
import { FieldsPage } from "@/features/farming/components/fields-page";

export const metadata: Metadata = { title: "Talhões" };

export default function FieldsRoute() {
  return (
    <Suspense fallback={<LoadingState />}>
      <FieldsPage />
    </Suspense>
  );
}
