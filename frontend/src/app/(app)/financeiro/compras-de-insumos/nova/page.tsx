import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";

import { InputPurchaseCreateView } from "./input-purchase-create-view";

export const metadata: Metadata = { title: "Registrar compra de insumos" };

export default function InputPurchaseCreateRoute() {
  return (
    <FreshPage>
      <Suspense>
        <InputPurchaseCreateView />
      </Suspense>
    </FreshPage>
  );
}
