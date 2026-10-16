import type { Metadata } from "next";

import { ProductEditPage } from "@/features/inventory/components/product-form";

export const metadata: Metadata = { title: "Produto" };

export default async function ProductRoute({ params }: PageProps<"/estoque/produtos/[id]">) {
  const { id } = await params;
  return <ProductEditPage id={id} />;
}
