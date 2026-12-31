import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { BrokerDebitsPage } from "@/features/finance/components/broker-debits-page";

export const metadata: Metadata = { title: "Devoluções de corretor" };

export default function BrokerDebitsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <BrokerDebitsPage />
      </Suspense>
    </FreshPage>
  );
}
