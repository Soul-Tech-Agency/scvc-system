import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { InvoiceAttachPage } from "@/features/fiscal/components/invoice-attach-form";

export const metadata: Metadata = { title: "Anexar nota recebida" };

function single(value: string | string[] | undefined): string | null {
  return typeof value === "string" ? value : null;
}

export default async function InvoiceAttachRoute({ searchParams }: PageProps<"/fiscal/notas/anexar">) {
  const query = await searchParams;
  return (
    <FreshPage>
      <InvoiceAttachPage
        operation={single(query.operacao)}
        operationId={single(query.operacao_id)}
        returnPath={single(query.retorno)}
      />
    </FreshPage>
  );
}
