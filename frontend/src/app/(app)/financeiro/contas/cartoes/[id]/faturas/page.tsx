import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CardBillsPage } from "@/features/finance/components/card-bills-page";

export const metadata: Metadata = { title: "Faturas" };

export default async function CardBillsRoute({ params }: PageProps<"/financeiro/contas/cartoes/[id]/faturas">) {
  const { id } = await params;
  return (
    <FreshPage>
      <CardBillsPage cardId={id} />
    </FreshPage>
  );
}
