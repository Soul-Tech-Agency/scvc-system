import type { Metadata } from "next";
import { Suspense } from "react";

import { FreshPage } from "@/components/shared/fresh-page";
import { LoadingState } from "@/components/shared/loading-state";
import { IssuedDocumentPage } from "@/features/printable_forms/components/issued/issued-document-page";

export const metadata: Metadata = { title: "Documento emitido" };

export default async function IssuedDocumentRoute({ params }: PageProps<"/formularios/emitidos/[id]">) {
  const { id } = await params;
  return (
    <FreshPage>
      <Suspense fallback={<LoadingState rows={4} mobileRows={4} />}>
        <IssuedDocumentPage id={id} />
      </Suspense>
    </FreshPage>
  );
}
