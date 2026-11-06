import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { NewPurchaseRequestPage } from "@/features/procurement/components/purchase-request-form";

export const metadata: Metadata = { title: "Novo pedido" };

export default function NewPurchaseRequestRoute() {
  return (
    <FreshPage>
      <NewPurchaseRequestPage />
    </FreshPage>
  );
}
