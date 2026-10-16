import type { Metadata } from "next";

import { TitleEditPage } from "@/features/finance/components/title-form";

export const metadata: Metadata = { title: "Editar conta" };

export default async function PayableEditRoute({ params }: PageProps<"/financeiro/contas-a-pagar/[id]/editar">) {
  const { id } = await params;
  return <TitleEditPage id={id} kind="payable" />;
}
