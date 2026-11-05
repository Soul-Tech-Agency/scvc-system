import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ContractEditPage } from "@/features/finance/components/contract-form";

export const metadata: Metadata = { title: "Editar contrato" };

export default async function ContractEditRoute({ params }: PageProps<"/comercial/contratos/[id]/editar">) {
  const { id } = await params;
  return (
    <FreshPage>
      <ContractEditPage id={id} />
    </FreshPage>
  );
}
