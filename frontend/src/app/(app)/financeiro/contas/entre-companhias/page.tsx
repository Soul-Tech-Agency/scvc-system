import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { SharedAccountsPage } from "@/features/finance/shared-accounts/components/shared-accounts-page";

export const metadata: Metadata = { title: "Contas entre companhias" };

export default function SharedAccountsRoute() {
  return (
    <FreshPage>
      <SharedAccountsPage />
    </FreshPage>
  );
}
