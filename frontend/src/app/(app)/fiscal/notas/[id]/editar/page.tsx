import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { InvoiceEditPage } from "@/features/fiscal/components/invoice-attach-form";

export const metadata: Metadata = { title: "Editar a nota" };

function single(value: string | string[] | undefined): string | null {
  return typeof value === "string" ? value : null;
}

export default async function InvoiceEditRoute({
  params,
  searchParams,
}: PageProps<"/fiscal/notas/[id]/editar">) {
  const { id } = await params;
  const query = await searchParams;
  return (
    <FreshPage>
      <InvoiceEditPage
        id={id}
        operation={single(query.operacao)}
        operationId={single(query.operacao_id)}
        returnPath={single(query.retorno)}
      />
    </FreshPage>
  );
}
