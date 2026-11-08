import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { PartnerContractNewPage } from "@/features/finance/partner-contracts/components/partner-contract-form";

export const metadata: Metadata = { title: "Novo contrato de sócio" };

export default function NewPartnerContractRoute() {
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <PartnerContractNewPage />
      </Suspense>
    </FreshPage>
  );
}
