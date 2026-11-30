import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ServiceContractPage } from "@/features/finance/service-contracts/components/service-contract-page";

export const metadata: Metadata = { title: "Contrato de serviço" };

export default async function ServiceContractPageRoute({ params }: PageProps<"/comercial/contratos/servico/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ServiceContractPage id={id} />
      </Suspense>
    </FreshPage>
  );
}
