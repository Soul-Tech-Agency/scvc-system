import type { Metadata } from "next";

import { InvoiceEditPage } from "@/features/fiscal/components/invoice-attach-form";

export const metadata: Metadata = { title: "Editar a nota" };

export default async function InvoiceEditRoute({ params }: PageProps<"/fiscal/notas/[id]/editar">) {
  const { id } = await params;
  return <InvoiceEditPage id={id} />;
}
