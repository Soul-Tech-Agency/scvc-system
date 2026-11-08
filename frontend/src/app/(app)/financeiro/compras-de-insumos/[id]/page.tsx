import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { InputPurchasePage } from "@/features/finance/components/input-purchase-page";

export const metadata: Metadata = { title: "Compra de insumos" };

export default async function InputPurchaseRoute({ params }: PageProps<"/financeiro/compras-de-insumos/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <InputPurchasePage id={id} />
    </FreshPage>
  );
}
