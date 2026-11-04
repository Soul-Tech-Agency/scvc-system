import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { TitlePage } from "@/features/finance/components/title-page";

export const metadata: Metadata = { title: "Conta" };

export default async function ReceivableRoute({ params }: PageProps<"/financeiro/contas-a-receber/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <TitlePage id={id} kind="receivable" />
    </FreshPage>
  );
}
