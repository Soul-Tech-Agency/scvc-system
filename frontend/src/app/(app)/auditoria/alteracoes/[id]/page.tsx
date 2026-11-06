import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ChangeRecordPage } from "@/features/audit/components/change-record-page";

export const metadata: Metadata = { title: "Alteração" };

export default async function ChangeRecordRoute({ params }: PageProps<"/auditoria/alteracoes/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <ChangeRecordPage id={id} />
    </FreshPage>
  );
}
