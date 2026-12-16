import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { EncontrosPage } from "@/features/finance/components/encontros-page";

export const metadata: Metadata = { title: "Encontros de contas" };

export default function EncontrosRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={8} mobileRows={5} />}>
        <EncontrosPage />
      </Suspense>
    </FreshPage>
  );
}
