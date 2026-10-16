import type { Metadata } from "next";

import { RequestRecordPage } from "@/features/audit/components/request-record-page";

export const metadata: Metadata = { title: "Requisição" };

export default async function RequestRecordRoute({ params }: PageProps<"/auditoria/requisicoes/[id]">) {
  const { id } = await params;
  return <RequestRecordPage id={id} />;
}
