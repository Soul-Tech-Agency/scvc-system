import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { InvoiceEditPage } from "@/features/fiscal/components/invoice-attach-form";

export const metadata: Metadata = { title: "Editar a nota" };

export default async function InvoiceEditRoute({ params }: PageProps<"/fiscal/notas/[id]/editar">) {
  const { id } = await params;
  return (
    <FreshPage>
      <InvoiceEditPage id={id} />
    </FreshPage>
  );
}
