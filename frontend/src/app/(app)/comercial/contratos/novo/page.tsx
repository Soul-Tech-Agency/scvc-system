import type { Metadata } from "next";
import { Suspense } from "react";

import { ContractCreatePage } from "@/features/finance/components/contract-form";

export const metadata: Metadata = { title: "Novo contrato" };

export default function ContractCreateRoute() {
  return (
    <Suspense>
      <ContractCreatePage />
    </Suspense>
  );
}
