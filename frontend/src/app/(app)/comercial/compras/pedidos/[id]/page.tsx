import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";

import { PurchaseRequestRouteView } from "./purchase-request-route-view";

export const metadata: Metadata = { title: "Pedido de compra" };

export default async function PurchaseRequestRoute({ params }: PageProps<"/comercial/compras/pedidos/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <PurchaseRequestRouteView id={id} />
    </FreshPage>
  );
}
