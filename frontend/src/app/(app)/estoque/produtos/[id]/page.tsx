import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ProductEditPage } from "@/features/inventory/components/product-form";

export const metadata: Metadata = { title: "Produto" };

export default async function ProductRoute({ params }: PageProps<"/estoque/produtos/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <ProductEditPage id={id} />
    </FreshPage>
  );
}
