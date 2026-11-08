import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { SalePage } from "@/features/finance/components/sale-page";

export const metadata: Metadata = { title: "Venda" };

export default async function SaleRoute({ params }: PageProps<"/comercial/vendas/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <SalePage id={id} />
    </FreshPage>
  );
}
