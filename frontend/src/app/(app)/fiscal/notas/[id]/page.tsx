import type { Metadata } from "next";

import { InvoicePage } from "@/features/fiscal/components/invoice-page";

export const metadata: Metadata = { title: "Nota" };

export default async function InvoiceRoute({ params }: PageProps<"/fiscal/notas/[id]">) {
  const { id } = await params;
  return <InvoicePage id={id} />;
}
