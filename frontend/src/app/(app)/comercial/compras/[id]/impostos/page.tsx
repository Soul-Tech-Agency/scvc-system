import type { Metadata } from "next";

import { PurchaseWithholdingPage } from "@/features/finance/components/purchase-withholding-form";

export const metadata: Metadata = { title: "Impostos retidos da compra" };

export default async function PurchaseWithholdingRoute({ params }: PageProps<"/comercial/compras/[id]/impostos">) {
  const { id } = await params;
  return <PurchaseWithholdingPage id={id} />;
}
