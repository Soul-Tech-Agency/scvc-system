import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { PaymentAccountNewPage } from "@/features/party/components/payment-account-form";

export const metadata: Metadata = { title: "Parceiros" };

export default async function PaymentAccountNewRoute({
  params,
}: {
  params: Promise<{ id: string }>;
}) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <PaymentAccountNewPage partnerId={id} />
      </Suspense>
    </FreshPage>
  );
}
