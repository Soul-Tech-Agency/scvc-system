import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { RequestRecordPage } from "@/features/audit/components/request-record-page";

export const metadata: Metadata = { title: "Requisição" };

export default async function RequestRecordRoute({ params }: PageProps<"/auditoria/requisicoes/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <RequestRecordPage id={id} />
    </FreshPage>
  );
}
