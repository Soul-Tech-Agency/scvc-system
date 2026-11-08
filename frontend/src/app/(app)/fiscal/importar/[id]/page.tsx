import type { Metadata } from "next";

import { FreshPage } from "@/components/shared/fresh-page";
import { ImportBatchPage } from "@/features/fiscal/import/import-batch-page";

export const metadata: Metadata = { title: "Importar notas" };

export default async function ImportBatchRoute({ params }: PageProps<"/fiscal/importar/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <ImportBatchPage batchId={id} />
    </FreshPage>
  );
}
