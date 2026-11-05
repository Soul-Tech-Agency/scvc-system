import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { PurchaseRequestPage } from "@/features/procurement/components/purchase-request-page";

export const metadata: Metadata = { title: "Pedido de compra" };

export default async function PurchaseRequestRoute({ params }: PageProps<"/comercial/compras/pedidos/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <PurchaseRequestPage id={id} />
    </FreshPage>
  );
}
