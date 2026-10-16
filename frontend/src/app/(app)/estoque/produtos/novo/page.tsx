import type { Metadata } from "next";

import { ProductCreatePage } from "@/features/inventory/components/product-form";

export const metadata: Metadata = { title: "Novo produto" };

export default function ProductCreateRoute() {
  return <ProductCreatePage />;
}
