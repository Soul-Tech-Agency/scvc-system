import type { Metadata } from "next";

import { AccountEditPage } from "@/features/finance/components/account-form";

export const metadata: Metadata = { title: "Conta" };

export default async function AccountRoute({ params }: PageProps<"/financeiro/contas/[id]">) {
  const { id } = await params;
  return <AccountEditPage id={id} />;
}
