import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { PurchaseSplitPage } from "@/features/finance/split/components/purchase-split-page";

export const metadata: Metadata = { title: "Dividir a entrega entre contratos" };

export default async function PurchaseSplitRoute({ searchParams }: PageProps<"/comercial/compras/dividir">) {
  const query = await searchParams;
  const ticket = typeof query.ticket === "string" ? query.ticket : null;
  const voltar = typeof query.voltar === "string" ? query.voltar : null;
  return (
    <FreshPage>
      <PurchaseSplitPage ticketId={ticket} back={voltar} />
    </FreshPage>
  );
}
