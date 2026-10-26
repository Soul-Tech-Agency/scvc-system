import type { Metadata } from "next";

import { NewPurchaseRequestPage } from "@/features/procurement/components/purchase-request-form";

export const metadata: Metadata = { title: "Novo pedido" };

export default function NewPurchaseRequestRoute() {
  return <NewPurchaseRequestPage />;
}
