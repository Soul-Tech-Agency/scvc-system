import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { SaleSplitPage } from "@/features/finance/split/components/sale-split-page";

export const metadata: Metadata = { title: "Dividir a venda entre contratos" };

export default async function SaleSplitRoute({ params, searchParams }: PageProps<"/comercial/vendas/[id]/dividir">) {
  const { id } = await params;
  const query = await searchParams;
  const contrato = typeof query.contrato === "string" ? query.contrato : null;
  const voltar = typeof query.voltar === "string" ? query.voltar : null;
  return (
    <FreshPage>
      <SaleSplitPage id={id} contractId={contrato} back={voltar} />
    </FreshPage>
  );
}
