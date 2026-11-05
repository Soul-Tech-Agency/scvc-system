import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { ContractCreatePage } from "@/features/finance/components/contract-form";

export const metadata: Metadata = { title: "Novo contrato" };

export default function ContractCreateRoute() {
  return (
    <FreshPage>
      <Suspense>
        <ContractCreatePage />
      </Suspense>
    </FreshPage>
  );
}
