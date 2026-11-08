import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { InvoiceRoute as InvoiceView } from "./invoice-route";

export const metadata: Metadata = { title: "Nota" };

export default async function InvoiceRoute({ params }: PageProps<"/fiscal/notas/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <InvoiceView id={id} />
    </FreshPage>
  );
}
