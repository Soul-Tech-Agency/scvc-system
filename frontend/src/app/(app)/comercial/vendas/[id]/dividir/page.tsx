import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { SaleSplitPage } from "@/features/finance/components/sale-split-page";

export const metadata: Metadata = { title: "Dividir a venda entre contratos" };

export default async function SaleSplitRoute({ params }: PageProps<"/comercial/vendas/[id]/dividir">) {
  const { id } = await params;
  return (
    <FreshPage>
      <SaleSplitPage id={id} />
    </FreshPage>
  );
}
