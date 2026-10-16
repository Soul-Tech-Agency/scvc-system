import type { Metadata } from "next";

import { ContractEditPage } from "@/features/finance/components/contract-form";

export const metadata: Metadata = { title: "Editar contrato" };

export default async function ContractEditRoute({ params }: PageProps<"/comercial/contratos/[id]/editar">) {
  const { id } = await params;
  return <ContractEditPage id={id} />;
}
