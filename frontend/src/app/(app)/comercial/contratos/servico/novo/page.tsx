import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ServiceContractNewPage } from "@/features/finance/service-contracts/components/service-contract-form";

export const metadata: Metadata = { title: "Novo contrato de serviço" };

export default function NewServiceContractRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ServiceContractNewPage />
      </Suspense>
    </FreshPage>
  );
}
