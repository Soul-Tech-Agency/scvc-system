import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { InputPurchaseFormPage } from "@/features/finance/components/input-purchase-form";

export const metadata: Metadata = { title: "Registrar compra de insumos" };

export default function InputPurchaseCreateRoute() {
  return (
    <FreshPage>
      <InputPurchaseFormPage />
    </FreshPage>
  );
}
