import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { PartnerContractPage } from "@/features/finance/partner-contracts/components/partner-contract-page";

export const metadata: Metadata = { title: "Contrato de sócio" };

export default async function PartnerContractRoute({ params }: PageProps<"/comercial/contratos-de-socios/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <PartnerContractPage id={id} />
    </FreshPage>
  );
}
