import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { ServiceContractEditPage } from "@/features/finance/service-contracts/components/service-contract-form";

export const metadata: Metadata = { title: "Editar contrato de serviço" };

export default async function ServiceContractEditPageRoute({ params }: PageProps<"/comercial/contratos/servico/[id]/editar">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState />}>
        <ServiceContractEditPage id={id} />
      </Suspense>
    </FreshPage>
  );
}
