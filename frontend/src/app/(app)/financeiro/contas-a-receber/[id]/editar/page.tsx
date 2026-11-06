import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { TitleEditPage } from "@/features/finance/components/title-form";

export const metadata: Metadata = { title: "Editar conta" };

export default async function ReceivableEditRoute({ params }: PageProps<"/financeiro/contas-a-receber/[id]/editar">) {
  const { id } = await params;
  return (
    <FreshPage>
      <TitleEditPage id={id} kind="receivable" />
    </FreshPage>
  );
}
