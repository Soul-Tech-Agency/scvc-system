import type { Metadata } from "next";

import { PurchasePage } from "@/features/finance/components/purchase-page";

export const metadata: Metadata = { title: "Compra" };

export default async function PurchaseRoute({ params }: PageProps<"/comercial/compras/[id]">) {
  const { id } = await params;
  return <PurchasePage id={id} />;
}
