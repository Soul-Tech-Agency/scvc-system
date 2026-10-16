import type { Metadata } from "next";

import { ContractPage } from "@/features/finance/components/contract-page";

export const metadata: Metadata = { title: "Contrato" };

export default async function ContractRoute({ params }: PageProps<"/comercial/contratos/[id]">) {
  const { id } = await params;
  return <ContractPage id={id} />;
}
