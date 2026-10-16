import type { Metadata } from "next";

import { InputPurchasePage } from "@/features/finance/components/input-purchase-page";

export const metadata: Metadata = { title: "Compra de insumos" };

export default async function InputPurchaseRoute({ params }: PageProps<"/financeiro/compras-de-insumos/[id]">) {
  const { id } = await params;
  return <InputPurchasePage id={id} />;
}
