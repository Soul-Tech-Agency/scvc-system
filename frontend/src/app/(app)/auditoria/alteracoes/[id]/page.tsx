import type { Metadata } from "next";

import { ChangeRecordPage } from "@/features/audit/components/change-record-page";

export const metadata: Metadata = { title: "Alteração" };

export default async function ChangeRecordRoute({ params }: PageProps<"/auditoria/alteracoes/[id]">) {
  const { id } = await params;
  return <ChangeRecordPage id={id} />;
}
