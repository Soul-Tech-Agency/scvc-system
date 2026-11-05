import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ProductCreatePage } from "@/features/inventory/components/product-form";

export const metadata: Metadata = { title: "Novo produto" };

export default function ProductCreateRoute() {
  return (
    <FreshPage>
      <ProductCreatePage />
    </FreshPage>
  );
}
