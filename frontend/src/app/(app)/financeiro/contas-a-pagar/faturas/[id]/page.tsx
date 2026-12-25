import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CardBillPage } from "@/features/finance/components/card-bill-page";

export const metadata: Metadata = { title: "Fatura" };

export default async function CardBillRoute({ params }: PageProps<"/financeiro/contas-a-pagar/faturas/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <CardBillPage id={id} />
    </FreshPage>
  );
}
