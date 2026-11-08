import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { PaymentAccountEditPage } from "@/features/party/components/payment-account-form";

export const metadata: Metadata = { title: "Parceiros" };

export default async function PaymentAccountEditRoute({
  params,
}: {
  params: Promise<{ id: string; accountId: string }>;
}) {
  const { id, accountId } = await params;
  return (
    <FreshPage>
      <PaymentAccountEditPage partnerId={id} accountId={accountId} />
    </FreshPage>
  );
}
