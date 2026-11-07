import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { PartnerContractEditPage } from "@/features/finance/partner-contracts/components/partner-contract-form";

export const metadata: Metadata = { title: "Editar contrato de sócio" };

export default async function PartnerContractEditRoute({ params }: PageProps<"/comercial/contratos-de-socios/[id]/editar">) {
  const { id } = await params;
  return (
    <FreshPage>
      <PartnerContractEditPage id={id} />
    </FreshPage>
  );
}
