import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { InvoicePage } from "@/features/fiscal/components/invoice-page";

export const metadata: Metadata = { title: "Nota" };

export default async function InvoiceRoute({ params }: PageProps<"/fiscal/notas/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <InvoicePage id={id} />
    </FreshPage>
  );
}
