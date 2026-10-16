import type { Metadata } from "next";

import { TitlePage } from "@/features/finance/components/title-page";

export const metadata: Metadata = { title: "Conta" };

export default async function PayableRoute({ params }: PageProps<"/financeiro/contas-a-pagar/[id]">) {
  const { id } = await params;
  return <TitlePage id={id} kind="payable" />;
}
