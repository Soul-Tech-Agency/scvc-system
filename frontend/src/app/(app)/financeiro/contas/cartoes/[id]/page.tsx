import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { CardEditPage } from "@/features/finance/components/card-form";

export const metadata: Metadata = { title: "Cartão" };

export default async function CardRoute({ params }: PageProps<"/financeiro/contas/cartoes/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <CardEditPage id={id} />
    </FreshPage>
  );
}
