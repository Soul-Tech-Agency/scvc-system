import type { Metadata } from "next";

import { EditPurchaseRequestPage } from "@/features/procurement/components/purchase-request-form";

export const metadata: Metadata = { title: "Editar pedido" };

export default async function EditPurchaseRequestRoute({ params }: PageProps<"/comercial/compras/pedidos/[id]/editar">) {
  const { id } = await params;
  return <EditPurchaseRequestPage id={id} />;
}
