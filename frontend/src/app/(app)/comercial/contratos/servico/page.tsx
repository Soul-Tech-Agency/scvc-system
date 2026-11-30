import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ServiceContractsPage } from "@/features/finance/service-contracts/components/service-contracts-page";

export const metadata: Metadata = { title: "Contratos de prestação de serviço" };

export default function ServiceContractsRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ServiceContractsPage />
      </Suspense>
    </FreshPage>
  );
}
