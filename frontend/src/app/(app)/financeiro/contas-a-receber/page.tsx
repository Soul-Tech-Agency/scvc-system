import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { TitlesPage } from "@/features/finance/components/titles-page";

export const metadata: Metadata = { title: "Contas a receber" };

export default function ReceivablesRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <TitlesPage kind="receivable" />
      </Suspense>
    </FreshPage>
  );
}
