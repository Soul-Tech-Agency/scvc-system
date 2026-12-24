import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { TemplatesPage } from "@/features/printable_forms/components/templates/templates-page";

export const metadata: Metadata = { title: "Modelos" };

export default function TemplatesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={8} mobileRows={5} />}>
        <TemplatesPage />
      </Suspense>
    </FreshPage>
  );
}
