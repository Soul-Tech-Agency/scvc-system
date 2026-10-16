import type { Metadata } from "next";

import { InputPurchaseFormPage } from "@/features/finance/components/input-purchase-form";

export const metadata: Metadata = { title: "Registrar compra de insumos" };

export default function InputPurchaseCreateRoute() {
  return <InputPurchaseFormPage />;
}
