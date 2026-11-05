import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { EditPurchaseRequestPage } from "@/features/procurement/components/purchase-request-form";

export const metadata: Metadata = { title: "Editar pedido" };

export default async function EditPurchaseRequestRoute({ params }: PageProps<"/comercial/compras/pedidos/[id]/editar">) {
  const { id } = await params;
  return (
    <FreshPage>
      <EditPurchaseRequestPage id={id} />
    </FreshPage>
  );
}
