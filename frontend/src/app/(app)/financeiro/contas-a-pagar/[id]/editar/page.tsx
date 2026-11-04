import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { TitleEditPage } from "@/features/finance/components/title-form";

export const metadata: Metadata = { title: "Editar conta" };

export default async function PayableEditRoute({ params }: PageProps<"/financeiro/contas-a-pagar/[id]/editar">) {
  const { id } = await params;
  return (
    <FreshPage>
      <TitleEditPage id={id} kind="payable" />
    </FreshPage>
  );
}
