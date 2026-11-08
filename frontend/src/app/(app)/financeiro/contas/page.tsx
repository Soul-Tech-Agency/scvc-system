import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { AccountsPage } from "@/features/finance/components/accounts-page";

export const metadata: Metadata = { title: "Contas e caixa" };

export default function AccountsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={3} />}>
        <AccountsPage />
      </Suspense>
    </FreshPage>
  );
}
