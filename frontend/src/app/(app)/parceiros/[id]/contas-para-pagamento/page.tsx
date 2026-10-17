import type { Metadata } from "next";

import { PaymentAccountsPage } from "@/features/party/components/payment-accounts-page";

export const metadata: Metadata = { title: "Parceiros" };

export default async function PaymentAccountsRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <PaymentAccountsPage partnerId={id} />;
}
