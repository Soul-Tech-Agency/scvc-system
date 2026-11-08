import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { PaymentAccountsPage } from "@/features/party/components/payment-accounts-page";

export const metadata: Metadata = { title: "Parceiros" };

export default async function PaymentAccountsRoute({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return (
    <FreshPage>
      <PaymentAccountsPage partnerId={id} />
    </FreshPage>
  );
}
