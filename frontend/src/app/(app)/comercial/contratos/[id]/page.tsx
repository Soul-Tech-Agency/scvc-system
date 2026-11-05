import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ContractPage } from "@/features/finance/components/contract-page";

export const metadata: Metadata = { title: "Contrato" };

export default async function ContractRoute({ params }: PageProps<"/comercial/contratos/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <ContractPage id={id} />
    </FreshPage>
  );
}
