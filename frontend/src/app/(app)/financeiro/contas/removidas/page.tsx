import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { RemovedAccountsPage } from "@/features/finance/components/removed-accounts-page";

export const metadata: Metadata = { title: "Contas removidas" };

export default function RemovedAccountsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={3} />}>
        <RemovedAccountsPage />
      </Suspense>
    </FreshPage>
  );
}
