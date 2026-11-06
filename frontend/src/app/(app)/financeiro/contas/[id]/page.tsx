import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { AccountEditPage } from "@/features/finance/components/account-form";

export const metadata: Metadata = { title: "Conta" };

export default async function AccountRoute({ params }: PageProps<"/financeiro/contas/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <AccountEditPage id={id} />
    </FreshPage>
  );
}
