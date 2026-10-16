import type { Metadata } from "next";

import { TitlePage } from "@/features/finance/components/title-page";

export const metadata: Metadata = { title: "Conta" };

export default async function ReceivableRoute({ params }: PageProps<"/financeiro/contas-a-receber/[id]">) {
  const { id } = await params;
  return <TitlePage id={id} kind="receivable" />;
}
